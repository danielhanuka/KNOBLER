BLOCKED: Cargo is denied permission to create its target directory in this worktree. The owner or supervisor must resolve the sandbox/build-directory permission issue and run the tests; do not bypass the denial.

# Report T129
1. Task T129, branch `task-T129`, base `66de9990a373fd7de3aa1c9d75883153f20b366e`, Codex GPT-6, with parallel Codex workers.
2. Environment: MacBook Pro arm64, Darwin 27.2.0; rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05).
3. Acceptance: export from a daemon with a real project, history, attachments and evidence; restore and restart with equal counts, hashes and readable Hebrew; refuse corruption and non-empty root with Hebrew errors; list re-pairing and scan export for secrets.
   - `cargo test -p knoblerd --test export -- --nocapture`
   - Output: `error: Operation not permitted (os error 1) at path "/Users/owner/Developer/KNOBLER-wt/T129/targetIw99in"`
   - Result: unverified; build did not begin. CLI refusal tests (`cargo test -p kn --test export_errors -- --nocapture`) are also unverified. The daemon's secret-refusal unit test is unverified.
   - `cargo check -p kn`
   - Output: `error: Operation not permitted (os error 1) at path "/Users/owner/Developer/KNOBLER-wt/T129/targettFNkmk"`
   - Result: unverified; build did not begin.
   - `cargo fmt --package kn` -> passed (no output).
   - `git diff --check` -> passed (no output); untracked files not included by this command.
   - REL-05 tagged document set: unverified in this task; document changes are outside the task paths and T24/T94 own the relevant document delivery.
4. Fixture hashes: no external fixtures used in the added tests. Hebrew corpus reference hashes: `fixtures/hebrew/corpus.json` d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3; `fixtures/hebrew/messages.json` dedfe4e5ef649addc9a4dc563579123d01d0107e831b7136198a33ac2af1999c. Corpus rendering, copy, accessibility and device checks are unverified; the changed surface is terminal messages, and no visual device audit was run.
5. Files changed:
   - `crates/kn/Cargo.toml`: restore dependencies.
   - `crates/kn/src/main.rs`: export and offline restore commands.
   - `crates/kn/tests/export_errors.rs`: Hebrew refusal and preservation tests.
   - `crates/knoblerd/Cargo.toml`: private staging dependency.
   - `crates/knoblerd/src/rpc.rs`: daemon command, scan, and unit test.
   - `crates/knoblerd/tests/export.rs`: end-to-end acceptance test.
   - `evidence/T129/CHECKPOINT.md`, `evidence/T129/REPORT.md`: handoff.
6. Requests: Cargo automatically modified `Cargo.lock` outside the authorized paths while attempting the check. Supervisor must restore/regenerate it according to the merge protocol. `Operation not permitted` occurred on Cargo target creation as quoted above; resolve the sandbox permission through the supervisor. No contract change requested.
7. Open risks: none of the new code or tests compiled or executed in this session. Verify the full acceptance and terminal Hebrew behavior after the permission issue is resolved; do not treat these changes as ready to merge on this report alone.
