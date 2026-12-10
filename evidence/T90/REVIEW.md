# Review T90 — claude-api-sonnet (implementer: Grok 4.7)
1. Rebuilt from branch task-T90 (HEAD 6818bb5). `CARGO_TARGET_DIR`/`TMPDIR` under `.knobler-dev/tmp/T90/`. `cargo test -p knobler-learn --test intel -- --test-threads=8` -> `test result: ok. 7 passed; 0 failed`. Supervisor CHECKS.txt: `CHECKS: PASS` (ci --fast).
2. Accept clause (pinned upstream change detected, evaluated in isolated worktree, reported with evidence): rerun by me via `pinned_upstream_change_is_detected_evaluated_and_reported_in_hebrew` -> pass. I read the test: it runs a real local HTTP server with ETag, baselines, changes the body (GPL-3.0-only), asserts token `block:license:GPL-3.0-only`, a git worktree whose `--git-common-dir` is under the intel root and not the product repo, `HEAD` equals base_commit, report.json sha256 equals the reported evidence digest, Hebrew text and one phone alert, then a 304 third cycle with no new alert and `If-None-Match` sent. Tokens come from `filter.rs` (computed from parsed documents); evaluate.rs really runs `git init/worktree add`. No constant verdicts or hardcoded fixture names in product code.
3. Scope: `python3 scripts/plan.py scope T90` -> `21 files changed, 0 out of scope`.
4. Adversarial probe (temporary test file, removed): Upstream pin Apache-2.0 baselined, then changed with commit bbb222 and: same license -> alert, token `pin:bbb222:Apache-2.0:1.0.0:kcp-v0`; AGPL-3.0-only -> `block:license:AGPL-3.0-only`; `MIT OR GPL-2.0-only` -> `review:license:MIT_OR_GPL-2.0-only`. Verdicts differ by input, so they are computed. (An Apache->MIT change also yields `review:license`, which is sensible.)
5. Defects: none.

Open at requirement level
- HTTPS pins (live NVD/GitHub/registries/arXiv) are only reachable through an injected Transport; `HttpTransport` has no TLS. Live polling unverified.
- Hebrew rendering on Mac/iPhone (visual order, VoiceOver) unverified, needs device.
- Weekly scheduling/daemon wiring and real quarantined-model summaries are not exercised beyond the taint-journal test.

VERDICT: PASS
