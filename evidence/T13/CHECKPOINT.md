# Checkpoint T13 — 2026-12-06 — Claude Code, Sonnet 5.5
## Done
- Adapter kit: crates/knobler-providers/src/{manifest,classify,adapter,policy,recording,redact,contract}.rs, CLI main.rs.
- Manifests adapters/ollama.json (live verified), adapters/codex.json (live unverified).
- Recordings adapters/recordings/: ollama.jsonl (recorded), codex.*.synthetic.jsonl (shape only).
- Tests tests/contract.rs: 14 pass; clippy -D warnings clean.
## Next
- Owner, outside the sandbox: record and run the Codex adapter live (see adapters/recordings/README.md).
## Decisions
- Codex is the second adapter: its login is unreachable in the sandbox, so live is `unverified`; synthetic fixtures are labelled and not counted as recordings.
- Build with CARGO_TARGET_DIR=/tmp/t13-target (target/ is not writable in the sandbox).
## Open questions / blockers
- Codex billing `included` rests on documented ChatGPT sign-in evidence, not a live check.
## How to verify what is done
- `CARGO_TARGET_DIR=/tmp/t13-target cargo test -p knobler-providers` -> 14 passed

# Checkpoint T13 (review) — 2026-12-06 — Claude Code, Opus 5.5 (reviewer)
## Done
- Rebuilt (CARGO_TARGET_DIR=/tmp/t13-review-target), 14/14 tests, clippy clean.
- Clause 1 replay: ollama recorded PASS; codex synthetic PASS (not a recording).
- Clause 2 live ollama PASS; codex unreachable in reviewer sandbox too (`~/.codex: Operation not permitted`).
- Clause 3 seeded drift: 4 of 5 of my own seeds fail the suite; the fifth (an error string on ollama stdout) passes (text-lines limit).
- Clauses 4 and 5: quota test, credential-path refusals, static scan, lsof during live run: loopback only.
## Next
- Owner: record codex outside the sandbox (adapters/recordings/README.md).
## Decisions
- Verdict PASS: the clause carve-out allows codex to stay unverified until it is recorded outside the sandbox.
## Open questions / blockers
- none
## How to verify what is done
- see evidence/T13/REVIEW.md
