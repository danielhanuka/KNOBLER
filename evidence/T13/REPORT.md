# Report T13
1. Task T13, branch `task-T13`, base 6b1280d, Claude Code / Sonnet 5.5.
2. Environment: macOS (Darwin 27.2.0), cargo 1.100.1, ollama 0.40.21, codex-cli 0.174.0. Sandbox: target dir `/tmp/t13-target`.
3. Acceptance
 - **Both adapters pass the contract suite from recordings.**
   `knobler-providers verify adapters/ollama.json adapters/recordings/ollama.jsonl` -> `ollama replay[recorded] SUITE PASS`.
   Codex: `tests/contract.rs::both_adapters_pass_from_recordings` passes, but only from a `synthetic` shape fixture, not a recording. Result: ollama pass; codex **unverified** (no real recording).
 - **Local-runtime adapter also live.**
   `knobler-providers live adapters/ollama.json qwen2.5-coder:1.5b "reply with the single word ok"` -> 17 PASS lines, `ollama live SUITE PASS`. Result: pass.
 - **CLI adapter the sandbox cannot reach is unverified live.**
   `knobler-providers record adapters/codex.json ...` -> codex itself failed: `Failed to read config file ~/.codex/config.toml: Operation not permitted`. The attempt was discarded. Manifest `"live": "unverified"`. Result: as specified (unverified until recorded outside the sandbox).
 - **Seeded drift fails the suite.** `seeded_drift_fails_the_suite` (renamed event, moved field, renamed terminator, truncated line, failed text session) -> all fail the suite. pass.
 - **Simulated quota exhaustion yields a paused step or eligible fallback.** `quota_is_typed_never_retried_and_pauses_or_falls_back` (window `weekly` parsed, Fallback to an owner-allowed eligible adapter, Pause otherwise, metered never a fallback) and live `new_adapter_needs_no_shared_code_change` (stderr quota, one process). pass.
 - **No adapter opens a provider credential file.** `no_adapter_code_opens_credential_files` (static scan: only manifest.rs and recording.rs read files, both call `deny_credential_path`; credential markers absent from other source), `provider_secrets_are_stripped_from_child_environment` (runtime: OPENAI/ANTHROPIC keys in the parent are absent in the child). pass.
 - SEC-07 `paid_or_unknown_billing_blocks_dispatch` pass. ORC-02 `eligibility_and_selected_model_recorded` (executor `ollama:qwen2.5-coder:1.5b`) pass. SEC-10 `outbound_hosts_are_official_or_loopback` pass; runtime `lsof -i -a -c ollama` during a live run showed only `127.0.0.1:11434 (LISTEN)`. ORC-13 `new_adapter_needs_no_shared_code_change` pass (manifest-only adapter over `sh`, live).
   Command: `CARGO_TARGET_DIR=/tmp/t13-target cargo test -p knobler-providers` -> `14 passed; 0 failed`. `cargo clippy --all-targets -- -D warnings` clean.
4. Fixture hashes (sha256)
   - ollama.jsonl bb13d0d31ab3290cb9d1fbae62cba4fe30d0f2f69b48c665801f757e46c4a43a
   - codex.synthetic.jsonl 3e370c59b1d5b42ecf6862752dff8224a42930b6315bf1ee07346ed0c9d48535
   - codex.quota.synthetic.jsonl 38022e91a59e0012987331a6624eafe35c0a016568c6488c6d52d9fe6bc44e9b
5. Files: crates/knobler-providers/{Cargo.toml,src/*.rs,tests/contract.rs}; adapters/{ollama,codex}.json; adapters/recordings/*. Cargo.lock changed (regenerate at merge).
6. Requests: none needed outside paths. `Operation not permitted`: writing `target/` and `crates/target` (used /tmp), and Codex reading its own config.
7. Open risks: Codex event map is from vendor docs, unvalidated against a real stream; Codex `included` billing is documented, not live-checked, so the owner should confirm before dispatch. Claude Code adapter eligibility stays unresolved per KNOBLER-3-UPSTREAM.md. ACP transport is declared in the manifest but no ACP plumbing exists yet. Live cancel kills only the direct child, not its process group. Next: owner records Codex outside the sandbox and runs `live`.
