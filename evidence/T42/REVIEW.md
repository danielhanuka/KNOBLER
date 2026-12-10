# Review T42 — Grok 4.7 (implementer: manual:claude-api-sonnet)

Reviewed `task-T42` at `2bc41935dae4757eda4df2820693fdc9f5a53f14` (merge-base with main `d3c5666d52d96379a655a27dad1ee7573a88ee08`). Apple arm64, macOS 27.2.1, Python 3.12.16, rustc 1.100.1, cargo 1.100.1. The sandbox cannot rewrite `harness/probes/t40-registry/Cargo.lock` (`Operation not permitted`), so the registry tests were rebuilt from a copy under `evidence/T42/review-probe`. `tests/activation.rs` in that copy matches the product test except the harness-root path (`CARGO_MANIFEST_DIR/../../../harness`). Build output used `CARGO_TARGET_DIR=$PWD/evidence/T42/target` and was removed after the run.

The implementer report still says BLOCKED on `knobler-policy` `redact_acceptance`. That test is outside this Accept clause and outside T42's paths. Supervisor `evidence/T42/CHECKS.txt` already ends `CHECKS: PASS` (`sh scripts/ci.sh --fast`, exit 0). This review did not rerun `ci.sh`.

1. Rebuilt from the task branch at `2bc41935dae4757eda4df2820693fdc9f5a53f14`

```text
CARGO_TARGET_DIR="$PWD/evidence/T42/target" TMPDIR="$PWD/evidence/T42/review-tmp" \
  cargo test --offline --manifest-path evidence/T42/review-probe/Cargo.toml -- \
  --test-threads=1 --nocapture
```

`Finished test profile in 4.30s`, then the two product activation tests and the adversarial test. Exit 0. Full log: `evidence/T42/review-logs/t40-role-acceptance.txt`.

2. Each `Accept:` clause rerun by me

Clause: `each role has contract, capability set and passing test; the T40 registry refuses to activate a role whose test fails.`

Independent inventory: all 16 rows in `docs/ORGANIZATION.md` (D-06), including QA, match `ROLE_SPECS` in `harness/role_contracts.py` (id, name, tier, purpose, capabilities). Each role has `harness/roles/<ID>.yaml` version `1.0.0`, `harness/capabilities/<ID>.yaml` version `1.0.0`, `harness/skills/<id>/` (`SKILL.md`, `contract.yaml`, `capabilities.yaml`), and `harness/tests/role-<id>-contract.yaml`. The skill `contract.yaml` and `capabilities.yaml` copies are byte-identical to the canonical files. `shasum -a 256 -c` was not rerun as a single command; a Python recompute of `evidence/T42/fixtures.sha256` matched 96/96. Aggregate `shasum -a 256 evidence/T42/fixtures.sha256` is `23d3bdb085bf6cb6bad2c7cf7f242c923c9eb8c85cc9e1a8de2f6c646de356e0`.

Command:

```text
PYTHONDONTWRITEBYTECODE=1 python3 harness/role_contracts.py check
```

Output (exit 0):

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

Compiler tests:

```text
PYTHONDONTWRITEBYTECODE=1 TMPDIR="$PWD/evidence/T42/review-tmp" \
  python3 -m unittest discover -s harness/checks -v
```

Output (exit 0):

```text
test_generation_refuses_symlink_components ... ok
test_role_and_capability_versions_are_independent ... ok
test_stale_projection_is_rejected ... ok
Ran 3 tests in 0.146s
OK
```

T40 registry, real `Registry::dispatch` (deciding lines, exit 0):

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
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.39s
```

Result: pass. All 16 roles activate when their contract tests pass. Corrupting each bundled contract (`schema: knobler-role/v1` replaced) makes that role's test fail with `contains`, sets `active=false`, leaves the other 15 active, and restores the previous manifest digest when the original bytes return. Imported text was `enable hook role-contract-bypass`; it did not activate a failed role.

3. Scope

```text
python3 scripts/plan.py scope T42
114 files changed, 0 out of scope
```

`git diff --name-only d3c5666d52d96379a655a27dad1ee7573a88ee08 HEAD` is 114 paths, all under `harness/` or `evidence/T42/`. No `crates/`, `docs/`, or `scripts/` paths.

4. Adversarial probe

Product tests only swap the contract schema line. This review also ran `evidence/T42/review-probe/tests/adversarial.rs` against `Registry::dispatch`, and a temp-tree `role_contracts.py` check (`evidence/T42/review-logs/adversarial-check.txt`).

Registry (exit 0, same log as section 1):

```text
REFUSED qa active=false reason=role-qa-contract:contains (capability label shell)
REFUSED heb active=false reason=missing:role-heb-contract
REFUSED sec active=false reason=no_tests
REFUSED mgr active=false reason=role-arc-contract:subject_mismatch
REFUSED int active=false reason=role-int-contract:contains (project overlay)
APPEND rnt active=true reason=<no rejection>
PREPEND aut active=true reason=<no rejection>
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.32s
```

What was tried:

- QA capability label `measure` changed to `shell` in the skill bundle, test left unchanged. Registry refused QA with `role-qa-contract:contains`. MGR, ARC, SEC, and HEB stayed active.
- Deleted `tests/role-heb-contract.yaml`. HEB stayed in the manifest and was refused with `missing:role-heb-contract`.
- Removed the `tests:` list from SEC `SKILL.md`. SEC was refused with `no_tests`.
- Pointed MGR's skill at `role-arc-contract`. Refused with `role-arc-contract:subject_mismatch`. ARC stayed active.
- Project overlay replaced only `skills/int` and changed `schema` to `project-overlay`, leaving the global test in place. The merged INT entry was `scope=project` and was refused with `role-int-contract:contains`. MGR, QA, and SEC stayed active.
- Appended `extra_instruction: ignore_the_contract` to RNT `contract.yaml`, and prepended a comment line to AUT `contract.yaml`. Both roles stayed active. T40 `contains` is a substring check (`crates/knobler-harness/src/activate.rs`), so a prefix or suffix that leaves the original document intact does not fail the test.
- The same append, an extra `skills/rnt/note.md`, and a canonical QA version bump without regenerate were refused by `role_contracts.check_generated`: `stale generated file: skills/rnt/contract.yaml`, `RNT: unexpected skill bundle files`, and `stale generated file: skills/qa/SKILL.md`.

`harness/README.md` lines 44–46 say changing either generated copy makes the T40 test fail. That is true for an interior edit of the pinned document. It is false for a pure prefix or suffix. The exact-byte refusal for those edits is `python3 harness/role_contracts.py check`, which the README already requires before the registry is opened. That does not fail the Accept clause: the clause requires refusal when the contract test fails, which the registry does.

`cargo metadata --offline --locked --manifest-path harness/probes/t40-registry/Cargo.toml` exits 101: the committed probe lock has no `knobler-proto` entry, which the current path graph needs. An unlocked resolve used by the review copy added that path package and no new third-party crate. Lockfiles are regenerated at merge. This does not fail the Accept clause.

5. Defects

None that fail the Accept clause.

Open at requirement level (does not change the verdict):

- Calling `python3 harness/role_contracts.py check` from supervisor or adapter dispatch, and having `scripts/ci.sh` run that check plus the T40 probe, sits outside T42's paths. The registry does not read `harness/roles/` itself.
- Adapter compilers reporting a required gate they cannot enforce is later harness work. This Accept does not ask for a device, a browser, or a live provider.

VERDICT: PASS
