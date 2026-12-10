# Checkpoint T90 — 2026-12-06 06:22 IST — Grok 4.7
## Done
- Technology intelligence is in `crates/knobler-learn/src/intel/` with an offline `knobler-learn cycle` binary and `crates/knobler-learn/tests/intel.rs`.
- Accept clause (pinned upstream change detected, evaluated in an isolated git worktree, reported with Hebrew evidence): pass. Command and verbatim output are in `evidence/T90/REPORT.md` and `evidence/T90/cargo-test.log`.
- Supporting checks in the same run also passed: phone stays quiet unless the decision token changes, a provider CLI upgrade replays recorded sessions before adopt, NVD/GHSA/registry/terms/protocol filters run without a model, a license-file byte change is a decision, and the scripted builtin catalog cycle finished in 5 ms.
## Next
- The supervisor reviews and, from the main checkout, submits T90. This session did not commit, merge, or push. The branch `task-T90` still points at `2b2eb419f31b338fcca297eeffdf9ff57e5bd0e7`; the change is in the working tree.
## Decisions
- Fetches go through a `Transport`. `HttpTransport` speaks HTTP/1.1 conditional GET and refuses redirects. Tests and the offline cycle use a scripted transport or a local socket. No new network crate and no model call. HTTPS catalog URLs are polled only through an injected transport.
- The catalog pin is the previous decision. The first matching poll is a baseline and does not alert. A later token change is a decision change: isolated worktree, Hebrew report, phone alert.
- A provider CLI version is not activated unless recorded sessions replay to the same digest. `adopt_cli` refuses otherwise and keeps the active version.
- Display Hebrew isolates technical values with U+2066/U+2069. `report.json` and stored tokens stay free of bidi controls.
- `git status` in the acceptance test uses `--untracked-files=all`, because the default listing collapses an untracked `evidence/` directory to one line.
- Evaluation git repos are created under the intel root with `GIT_DIR` and `GIT_WORK_TREE` cleared. They do not use the product repository.
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T90/target TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T90/ cargo test -p knobler-learn --test intel -- --nocapture --test-threads=8` -> 7 passed. The pinned-upstream test prints a worktree whose `--git-common-dir` is under that temp root, `evidence/REPORT.md` untracked, and Hebrew starting with `מודיעין טכנולוגי`.
- Full crate: the same env and `cargo test -p knobler-learn -- --test-threads=8` -> 13 lib + 15 academy + 8 compounding + 11 evals + 7 intel passed (see `evidence/T90/cargo-test.log`).
