# Verification report

## Requirement state and evidence

[REQUIREMENTS](REQUIREMENTS.md) defines acceptance. For each requirement, [TRACEABILITY](TRACEABILITY.md) lists its task IDs and the number the supervisor has marked done. Each listed ID maps directly to `evidence/<ID>/` at the same revision. Open its `REPORT.md` for the component, tested revision, acceptance command and observed result, `CHECKS.txt` for recorded supervisor checks, and `REVIEW.md` for the independent verdict. A missing record leaves that evidence unverified. A partial done count identifies partial task coverage. An independent pass requires a review of the relevant acceptance case.

Use the [task ledger](../IMPLEMENTATION_TODOS.md) for task scope and the [architecture](ARCHITECTURE.md) for component ownership. Record which acceptance cases were exercised, failed or blocked even when their tasks remain open.

## Release record

| Field | Phase 0 documentation baseline (historical; the current candidate is in the next table) |
|---|---|
| Source baseline | `10162667236a9835287fe6f4c0d219cfd97f576d` |
| Release tag and install checks | Unverified. T22 owns tagged installation and signing evidence. |
| Daily-use walkthrough | Unverified. T24 owns the owner handoff and defect reporting against run IDs. |
| Hebrew guide and quick start | Draft in [USER_GUIDE_HE](USER_GUIDE_HE.md). Owner review pending. |
| Documentation and build-tool pin | See [T05 report](../evidence/T05/REPORT.md). |

For each milestone case, record requirement and component, exact tag and commit, target device and OS, fixture hash, replay steps, expected and actual result, evidence path, reviewer and verdict. Capture client reconnect and revision-bound approval, worker interruption and recovery, provider eligibility, and the Hebrew audit as their gates become available. Keep signing expiry and physical-device checks with the release evidence.

## Current release candidate

| Field | `phase2-rc8` |
|---|---|
| Source | tag `phase2-rc8`, commit `dd645f01fe53240ebfea7a41928be8c3813a9671`, ad-hoc signed (D-14) |
| Automated verification | Full CI, installed-build gate (T116), local-model replay, connection sample and backup/restore replay by the lead on 12 Dec 2026: see [`evidence/T23/LEAD_RC8.md`](../evidence/T23/LEAD_RC8.md) and the [release notes](RELEASE_NOTES_phase2-rc8.md) |
| Owner acceptance card (T23) | Pending. Phone approval and STOP, reading plan and diff in the clients, relaunch and Resume, and a run with the network physically off are the owner's steps. |
| Hebrew guide and quick start | Draft in [USER_GUIDE_HE](USER_GUIDE_HE.md); T94 finishes it. Owner review pending. |
| Final gate | G8 is open. |
