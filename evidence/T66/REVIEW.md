# Review T66 — grok:default (implementer of this tree: grok:default attempt 13; assignment label: codex:default)

Reviewed at `279badc9e75e94dd6a02d8bfe9d88f41cd539abd` on branch `task-T66`. rustc 1.100.1, cargo 1.100.1, ollama 0.40.21 (`/opt/homebrew/bin/ollama`, Mach-O arm64). The previous review at `3bb23ae` was `VERDICT: FAIL` (unlicensed `apple-fm` on the kit; `OLLAMA_HOST` reached the version probe). This pass reruns the Accept clauses on the tree after that fix. Supervisor `evidence/T66/CHECKS.txt` ends `CHECKS: PASS`; that `ci.sh --fast` run was not repeated. Transcripts: `evidence/T66/review-build.txt`, `evidence/T66/review-cargo-test.txt`, `evidence/T66/review-cli.txt`.

The commit message and `evidence/T66/REPORT.md` name the implementer as grok:default (attempt 13). The review assignment names codex:default. Git history of this task is `b5e77e7` (claude:sonnet) then `5b45de3` (grok:default).

## 1. Rebuilt from the task branch at 279badc

```
cargo build --offline -p knobler-providers --bins
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.02s
BUILD_RC=0
cargo test --offline -p knobler-providers --tests -- --include-ignored --nocapture --test-threads=1
```

`tests/contract.rs`: `test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s`

`tests/offline.rs`: `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.70s`

`TEST_RC=0`. Result of the rebuild: pass.

## 2. Each Accept clause rerun

### each passes the adapter contract suite live and from its recording — pass

Kit offered:

```
$ target/debug/knobler-providers eligible adapters
codex
ollama
rc=0
$ target/debug/knobler-providers manifests adapters
codex binary=codex billing=Included eligible=true live=unverified
ollama binary=ollama billing=Included eligible=true live=verified
rc=0
```

`adapters/apple-fm.json` is absent. Direct binary:

```
$ fm respond --model system --no-stream --text='reply with the single word ok'
YOU HAVE NOT AGREED TO THE FOUNDATION MODELS CLI LEGAL NOTICE & TERMS.
Agreeing to the Foundation Models CLI Legal Notice & Terms applies to every user on the machine, so it must be run as a privileged user (e.g. 'sudo fm license').
fm_rc=69
```

Checked-in recording (`origin` `recorded`, `cli_version` `ollama version is 0.40.21`, sha256 `bb13d0d31ab3290cb9d1fbae62cba4fe30d0f2f69b48c665801f757e46c4a43a`):

```
$ target/debug/knobler-providers verify adapters/ollama.json adapters/recordings/ollama.jsonl
ollama replay[recorded] PASS text_event kinds=["text", "turn_done"]
ollama replay[recorded] PASS turn_done_last kinds=["text", "turn_done"]
ollama replay[recorded] PASS spawned_once spawns=1
ollama replay[recorded] SUITE PASS
rc=0
```

Live, same model and prompt:

```
$ target/debug/knobler-providers live adapters/ollama.json qwen2.5-coder:1.5b "reply with the single word ok"
ollama live PASS capabilities_declared version=ollama version is 0.40.21 evidence_at=2026-12-06T00:00:00Z
ollama live PASS text_event kinds=["text", "turn_done"]
ollama live PASS turn_done_last kinds=["text", "turn_done"]
ollama live PASS spawned_once spawns=1
ollama live SUITE PASS
rc=0
```

Fresh recording under `OLLAMA_HOST=http://203.0.113.10:11434` (documentation address, not a host this machine was already using): `record_rc=0`, header `cli_version` `ollama version is 0.40.21`, `origin` `recorded`, stdout `ok`, exit 0. `verify` of that file: `ollama replay[recorded] SUITE PASS`, `verify_rc=0`. The same variable on `live` again: `ollama live SUITE PASS`, `live_host_rc=0`, version line `ollama version is 0.40.21`.

`cargo test` includes `a_refused_license_is_auth_required_and_is_not_on_the_kit` and `the_kit_offers_no_adapter_without_a_passing_recording`. Both passed. The refusal fixture `crates/knobler-providers/tests/fixtures/fm-unlicensed.jsonl` (sha256 `973c28593b13d01dfe81dc7c3280fd7ac4e21c3e2ad31edc9b9d7ef07adce2b0`) is not on the kit.

Codex stays `live=unverified`. `verify adapters/codex.json adapters/recordings/codex.synthetic.jsonl` prints `codex replay[synthetic] SUITE PASS`. That is the T13 carve-out. A live Codex session was not run.

### adding the last one needed no change to shared adapter code — pass

```
$ shasum -a 256 -c evidence/T66/src-before-last-adapter.sha256
crates/knobler-providers/src/adapter.rs: OK
crates/knobler-providers/src/classify.rs: OK
crates/knobler-providers/src/contract.rs: OK
crates/knobler-providers/src/lib.rs: OK
crates/knobler-providers/src/main.rs: OK
crates/knobler-providers/src/manifest.rs: OK
crates/knobler-providers/src/policy.rs: OK
crates/knobler-providers/src/recording.rs: OK
crates/knobler-providers/src/redact.rs: OK
```

`new_adapter_needs_no_shared_code_change` passed inside the 20 contract tests (stand-in manifest over `sh`, live suite, no source edit).

The hash file is not an independent before-image. Commit `5b45de3` changes `adapter.rs` and `main.rs` (probe and `record` call `scrub_command`) and rewrites `evidence/T66/src-before-last-adapter.sha256` in the same commit. `shasum -c` therefore shows that the snapshot matches the current tree. The property the clause asks for is the passing stand-in test: a manifest that is not checked in runs on the shared kit. Under `crates/knobler-providers/src`, the only `ollama` string is the comment on `probe` at `adapter.rs` line 224. No manifest was added in `5b45de3`; `adapters/apple-fm.json` was removed.

### the offline scenario completes on the local model — pass

From `cargo test --offline -p knobler-providers --test offline -- --ignored --nocapture` (included in the command above):

```
test offline_scenario_from_the_recording ... ok
test offline_scenario_on_the_local_model ... network reachable: true
answer lines: 9
samples: 25; peers seen: {"127.0.0.1:11434", "127.0.0.1:56725", "127.0.0.1:56726", "127.0.0.1:56736"}
outbound (non-loopback) connections: []
ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.70s
```

The live half journaled the answer, reopened the store, and required a visible peer on `:11434` plus an empty non-loopback list. The model stopped after 9 lines of "count from 1 to 150". The test still required `turn_done` and a non-empty answer, and it passed.

## 3. Scope

```
$ python3 scripts/plan.py scope T66
25 files changed, 0 out of scope
```

That command diffs `main...HEAD` only. This review also wrote uncommitted files under `evidence/T66/` (`CHECKPOINT.md`, `REVIEW.md`, `review-build.txt`, `review-cargo-test.txt`, `review-cli.txt`). No product path was edited.

## 4. Adversarial probe

Cloud tags never spawn. A recording with the text line removed fails the suite. A manifest whose endpoint is a third-party router is refused.

```
$ target/debug/knobler-providers live adapters/ollama.json 'qwen2.5-coder:1.5b:cloud' "ok"
ollama live FAIL start_session Err(BudgetBlocked)
ollama live PASS spawned_once spawns=0
ollama live SUITE FAIL
rc=1

$ target/debug/knobler-providers live adapters/ollama.json 'glm-4.6:CLOUD' "ok"
ollama live FAIL start_session Err(BudgetBlocked)
ollama live PASS spawned_once spawns=0
ollama live SUITE FAIL
rc=1

$ target/debug/knobler-providers verify adapters/ollama.json /tmp/t66-ollama-tampered.jsonl
ollama replay[recorded] FAIL text_event kinds=["turn_done"]
ollama replay[recorded] SUITE FAIL
rc=1

$ target/debug/knobler-providers manifests /tmp/t66-bad
endpoint openrouter.ai is not an official or loopback host
router_rc=2
```

`spawned_once` is recorded as PASS when `spawns=0` (`contract.rs` accepts 0 or 1). The cloud runs still end `SUITE FAIL` because `start_session` is `BudgetBlocked`.

`OLLAMA_HOST` on the real binary, the case that failed the previous review:

```
$ OLLAMA_HOST=http://203.0.113.10:11434 ollama --version
Warning: could not connect to a running Ollama instance
Warning: client version is 0.40.21
```

Eight overlapping runs printed that pair every time. The same variable around `record` and `live` stored and printed `ollama version is 0.40.21` and both commands exited 0 with `SUITE PASS`. Unset, `ollama --version` prints `ollama version is 0.40.21`.

A background `lsof`/`netstat` loop during those commands recorded no line containing `203.0.113.10`, including during the raw control that does try the host. That sampler is too slow to treat an empty log as proof. A follow-up per-pid `lsof` loop did not finish within 78s and was killed. The daemon still answers `ollama version is 0.40.21`. The deciding observation is the version text: the unstripped client warns that it could not connect; the adapter's probe and the fresh recording do not.

`fm` remains unlicensed (exit 69) and is not offered. Withholding it matches the suite rule that `auth_required` is not a pass.

## 5. Defects

None.

## Open at requirement level

These do not change the verdict.

- CORE-07 "network disabled": the local-model scenario completed with an empty non-loopback list while `network reachable: true`. `KNOBLER_REQUIRE_OFFLINE=1` was not set. The empty offline connection list for the benchmark card is T92.
- AUT-05 candidates in `adapters/ELIGIBILITY.md` (Foundation Models until `sudo fm license`, Claude Code, Gemini CLI, Cursor Agent, Grok Build, Antigravity, OpenCode, llama.cpp, MLX) have no manifest.
- Codex live remains the T13 synthetic fixture. A live Codex session was not run.

VERDICT: PASS
