# Checkpoint T64 — 2026-12-06 — OpenCode GPT-6 Luna
## Done
- Accept clause: independently ran `TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T64/opencode python3 integrations/connectors/verify.py`; output ended `PASS: AUT-03 — 2/2 activated integrations expose configured, authenticated, last probe, tested operations and current failure; each has one permitted operation and one failure path.` Fresh persisted states and full output are in `evidence/T64/review-acceptance-current.txt`.
- Connector regression suite: independently ran `TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T64/opencode python3 -m unittest discover -s integrations/connectors/tests -v`; `Ran 17 tests ... OK` (full output in `review-unit-tests-current.txt`).
- Fast rebuild/checks: `TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T64/opencode sh scripts/ci.sh --fast` completed with `ci: PASS in 66s (--fast)` (full output in `review-ci-current.txt`).
- Adversarial probe: replaced a regular file with an outside-root symlink immediately before its descriptor-relative `os.open`; output `ADVERSARIAL PASS: open-time leaf symlink swap denied with path_outside_root; outside content not read` (in `review-adversarial-current.txt`).
- Scope: `python3 scripts/plan.py scope T64` -> `22 files changed, 0 out of scope`. `git diff --check` exited successfully with no output.
- Review: `evidence/T64/REVIEW.md` written with independent CI, acceptance, unit-test, scope, and adversarial results; final verdict PASS.
## Next
- Stop; reviewer work is complete.
## Decisions
- No product code changes; reviewer writes only in `evidence/T64/`.
- The reported attempted descriptor-relative fix must be validated by reproducing the earlier symlink race, not just by relying on its test summary.
## Open questions / blockers
- None so far.
## How to verify what is done
- `TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T64/opencode python3 integrations/connectors/verify.py` -> PASS for both activated integrations; full output in `review-acceptance-current.txt`.
- `TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T64/opencode python3 -m unittest discover -s integrations/connectors/tests -v` -> 17 tests, OK.
- `TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T64/opencode sh scripts/ci.sh --fast` -> ci PASS.
