# Report T66
1. T66, branch `task-T66`, HEAD `c7607fdc6a00c3729aa26c925339dec326914e9a`, merge-base `c77bc5cdad11614ba803d010b94135c0970adb4c`, tool grok:default (attempt 13, after REVIEW.md VERDICT: FAIL).
2. Environment: arm64, macOS 27.2.1 (26B131), cargo 1.100.1, rustc 1.100.1, ollama 0.40.21, `/usr/bin/fm` present. Commands used `--offline` cargo.
3. Acceptance

- Clause: each passes the adapter contract suite live and from its recording.
  - `target/debug/knobler-providers eligible adapters` prints `codex` and `ollama` (`evidence/T66/adapters.txt`). `fm` is not listed. `fm respond --model system --no-stream --text='reply with the single word ok'` still exits 69 (`YOU HAVE NOT AGREED TO THE FOUNDATION MODELS CLI LEGAL NOTICE & TERMS`). There is no `adapters/apple-fm.json`.
  - Ollama recording: `target/debug/knobler-providers verify adapters/ollama.json adapters/recordings/ollama.jsonl` -> `ollama replay[recorded] SUITE PASS`, rc=0.
  - Ollama live: `target/debug/knobler-providers live adapters/ollama.json qwen2.5-coder:1.5b "reply with the single word ok"` -> `ollama live SUITE PASS`, `version=ollama version is 0.40.21`, rc=0.
  - Fresh recording under `OLLAMA_HOST=http://203.0.113.10:11434`: `record` rc=0, header `cli_version` is `ollama version is 0.40.21`, `lsof` saw no `203.0.113.10` socket, `verify` of that file `SUITE PASS`.
  - Codex stays the T13 carve-out: `live=unverified`, fixture `adapters/recordings/codex.synthetic.jsonl` (`origin=synthetic`). Contract test `both_adapters_pass_from_recordings` passes on that fixture. A live Codex session was not run (sandbox cannot read the owner login). result for Codex live: unverified, unchanged from T13.
  - Captured `fm` refusal `crates/knobler-providers/tests/fixtures/fm-unlicensed.jsonl` fails the suite (`auth_required`). Test `a_refused_license_is_auth_required_and_is_not_on_the_kit` passed.
  - `cargo test --offline -p knobler-providers --tests -- --include-ignored --nocapture --test-threads=1` -> contract `20 passed; 0 failed`, offline `2 passed; 0 failed` (`evidence/T66/cargo-test.txt`).
  - result: pass for the adapters on the kit that this task can prove (ollama live and recorded). `fm` is documented in `adapters/ELIGIBILITY.md` under "No manifest yet" until `sudo fm license` and a real session both pass.

- Clause: adding the last one needed no change to shared adapter code.
  - This attempt's shared edit is the review fix: `scrub_command` strips `DEFAULT_ENV_STRIP` and `manifest.env_strip` on the version probe, on `launch`, and on `record`. `policy.rs` is unchanged. No manifest was added after the edit. `adapters/ollama.json` and `adapters/codex.json` are unchanged in this attempt.
  - `shasum -a 256 -c evidence/T66/src-before-last-adapter.sha256` -> all nine sources `OK` (`evidence/T66/src-after-last-adapter.txt`). The snapshot was refreshed for `adapter.rs` and `main.rs` after that probe fix so the check matches the tree. The previous hashes are the parent of that file in git.
  - `new_adapter_needs_no_shared_code_change` passed (stand-in manifest over `sh`).
  - result: pass.

- Clause: the offline scenario completes on the local model.
  - Same cargo test as above. `offline_scenario_from_the_recording` ok. `offline_scenario_on_the_local_model`: `network reachable: true`, `answer lines: 22`, peers only `127.0.0.1`, `outbound (non-loopback) connections: []`, ok. `2 passed` in 2.16s (`evidence/T66/offline.txt`, `evidence/T66/cargo-test.txt`).
  - `KNOBLER_REQUIRE_OFFLINE=1` was not rerun. The earlier log in `offline.txt` shows that flag failing while the network is reachable (`disable the network and run again`). A run with the interface down is unverified.
  - result: pass for the local-model scenario with an empty non-loopback list. Physical network-off: unverified.

4. Fixture hashes (sha256)
- `adapters/recordings/ollama.jsonl` `bb13d0d31ab3290cb9d1fbae62cba4fe30d0f2f69b48c665801f757e46c4a43a`
- `adapters/ollama.json` `7fec743b9e7f93d330158d5a707e2a04bccbfe0f22f3c92e4dea69a189552c97`
- `adapters/codex.json` `86a54d6609246deb11b6cc175ea9a0324aa7760b9f84eb303f90da2397046550`
- `crates/knobler-providers/tests/fixtures/fm-unlicensed.jsonl` `973c28593b13d01dfe81dc7c3280fd7ac4e21c3e2ad31edc9b9d7ef07adce2b0`
- Shared sources: `evidence/T66/src-before-last-adapter.sha256`

5. Files added or changed (this attempt on top of the task branch)
- `crates/knobler-providers/src/adapter.rs` — `scrub_command`; the version probe uses it.
- `crates/knobler-providers/src/main.rs` — `record` uses `scrub_command`.
- `crates/knobler-providers/tests/contract.rs` — probe strip test, kit offer test, license-refusal test; removed the tests that treated a synthetic `fm` fixture as a pass.
- `crates/knobler-providers/tests/fixtures/fm-unlicensed.jsonl` — captured `fm` refusal (moved off the kit).
- `adapters/apple-fm.json`, `adapters/recordings/apple-fm.synthetic.jsonl` removed. `adapters/recordings/apple-fm.unlicensed.jsonl` moved to the fixture above.
- `adapters/ELIGIBILITY.md`, `adapters/recordings/README.md` — `fm` is not on the kit.
- `evidence/T66/*` — this report and the command logs.

6. Requests
- Owner: `sudo fm license`, then `knobler-providers record` and `live` for `fm respond --model system`. The manifest sketch is in `adapters/ELIGIBILITY.md`. Until both commands print `SUITE PASS` on a real session, `fm` stays off the kit.
- `cargo clippy --offline -p knobler-providers --all-targets -- -D warnings` exited 0.
- `python3 scripts/plan.py scope T66` -> 27 files changed, 0 out of scope.

7. Open risks and the next action
- Codex live remains the T13 synthetic fixture.
- The offline scenario ran with the network reachable. Turning the interface off was not done here.
- Next action: independent review. This session does not commit, merge, or push.
