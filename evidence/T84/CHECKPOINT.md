# Checkpoint T84 — 2026-12-09 — OpenCode / GPT-6 Luna (reviewer)
## Done
- Acceptance clause `headless snapshot tests render the three depths on the Hebrew corpus`: reran `node --check web/surface/academy/academy.js && node web/surface/academy/test/academy.mjs`; output `academy: 22 fixtures x 3 depths ok` (syntax check exited 0).
- Requirement acceptance `ACA-01: Any event offers beginner, practical and advanced explanations citing the actual event`: reran `node web/surface/academy/test/academy.mjs`; output `academy: 22 fixtures x 3 depths ok`; suite asserts all three depth labels, event ID and quoted event text, plus `explainThis` emits `academy.explain` with the event ID.
- `npm --prefix web/surface test`: exit 0; headless corpus snapshots, KCP mock, and T51 checks passed.
- Independent adversarial HTML/bidi payload at all three depths: rendered as text, with no active nodes or bidi controls.
- `python3 scripts/plan.py scope T84 && git diff --check && git status --short`: `7 files changed, 0 out of scope`; no diff-check output; only reviewer checkpoint is modified.
## Next
- Stop; `evidence/T84/REVIEW.md` records all acceptance reruns, adversarial probe, final fast-CI result and PASS verdict.
## Decisions
- Judge the host-browser portion as deferred to T85/T86 as explicitly stated in the task's acceptance.
## Open questions / blockers
- None so far.
## How to verify what is done
- `node --check web/surface/academy/academy.js && node web/surface/academy/test/academy.mjs` -> `academy: 22 fixtures x 3 depths ok`.
