# T119 — lead run outside the sandbox, 10 Dec 2026 15:05

The review (attempt 4) was BLOCKED only on the installed-build gate, which cannot apply OS confinement inside the agent sandbox. Run from the `task-T119` worktree in a plain shell, as `REVIEW.md` asks:

```sh
CARGO_TARGET_DIR="$PWD/evidence/T119/.review-target" cargo build --locked -p knoblerd -p kn
python3 tests/installed/gate.py --bin-dir evidence/T119/.review-target/debug
```

Result (tail, verbatim):

```
stage ollama:run ok
stage ollama:commit ok
stage ollama:receipt ok (commit ad68cab63c, 1 receipt(s))
stage ollama:stop ok
stage ollama:resume ok
stage ollama:doctor ok
stage network ok (listeners and connections are loopback or the configured LAN address only)
note: ollama: ran model qwen2.5-coder:7b
GATE PASSED
```

All sim stages passed as well. Reviewer note kept open, low: `rpc.rs:2174` caps the diff after Git output is fully buffered; a Git failure yields an empty diff.
