# Documentation audit

Audit of every top-level and `docs/*.md` file against the ledger, `python3 scripts/plan.py orient` and the repository, 12 Dec 2026 (ledger: 120 of 131 merged, `phase2-rc8`). Only content that is clearly wrong was changed; files that `AGENTS.md` and the scripts reference were not moved or renamed.

## Changed

| File | Finding | Action |
|---|---|---|
| `README.md` | Stale: "117 of 130", "phase2-rc4", 14 emoji-led sections, no install steps, no provider table, rc4 client states. | Rewritten as a product showcase with current numbers, provider table, install steps and roadmap. |
| `README.he.md` | Did not exist. | Added as a natural Hebrew version, not a translation. |
| `docs/PROGRESS.md` | Described only the Phase 0 baseline as if current. | Added a dated "Current state" section; marked the baseline historical. |
| `docs/VERIFICATION_REPORT.md` | Release record was the Phase 0 baseline with "T22 owns tagged installation" as the latest word. | Marked the baseline historical; added a `phase2-rc8` record that points at the evidence and lists the owner steps still pending. |
| `docs/BENCHMARK_RESULTS.md` | Said there were no measured results, but T92 recorded a run (`evidence/T92/BENCHMARK_RESULTS.md`) including two missed targets (P04, P05). | Added a summary of that run and the link; no numbers beyond what the evidence states. |
| `docs/RECOVERY.md` (line 3 only) | "Runbook skeleton"; backup and restore are implemented (T129). The backup section itself is current and was not touched. | Reworded the intro line. |
| `docs/USER_GUIDE_HE.md` | Said installation instructions "will be published with the first demo"; they now exist. | Added a pointer to the README and release notes; kept the draft status (T94 owns the guide). |
| `CHANGELOG.md`, `SECURITY.md`, `CONTRIBUTING.md`, `docs/RELEASE_NOTES_phase2-rc8.md` | Did not exist. | Added. |

## Findings left as they are (with reason)

| File | Finding | Why unchanged |
|---|---|---|
| `docs/TRACEABILITY.md` | Generated; shows CORE-07 as open (8/9). | Never hand-edited; `plan.py trace` regenerates it. |
| `docs/DECISIONS.md` | Executor table is "State on 6 December 2026", older than the data in `tasks/executor_health.json`. | It is dated and labelled; DECISIONS wins over other documents and is owner-controlled. Candidate for a refresh note at T94. |
| `docs/CONNECTIVITY.md` | Reads as design ("QUIC via iroh or quiche", "Verify license"). T36 (spike) and T73 (implementation) are merged, so the text may predate the chosen design. | Not verifiable from the document alone; compare with `evidence/T36/` and `evidence/T73/` and update at T94. |
| `docs/PERFORMANCE_TARGETS.md` | Targets are proposed; D-05 is open. | Correct as stated. |
| `docs/MIGRATION_AUDIT.md`, `docs/RESEARCH_SYNTHESIS.md`, `docs/ORGANIZATION.md`, `docs/LEARNING_SYSTEM.md`, `docs/CONTRACTS.md`, `docs/ARCHITECTURE.md`, `docs/VISION.md`, `docs/REQUIREMENTS.md`, `docs/HEBREW_UX.md`, `docs/PARALLEL_EXECUTION.md` | No stale counts or rc references found. They are specifications; some describe intended behaviour whose acceptance is tracked per requirement in the traceability table. | No change needed. |
| `docs/THIRD_PARTY_NOTICES.md` | Release-checked against the SBOM by `scripts/license_check.py`. | Generated discipline; not edited. |
| `FABLE_REVIEW.md` (root) | A 6 Dec 2026 review of the seed folder ("no product code written", Command Line Tools only). It is a historical snapshot and is cited by DEV-04 for measured sizes. | Left; not linked from the new README. It misleads only if read as current. |
| `KNOBLER-3-PLAN.md` | Approved brief; its "Delivery also requires..." and phase text describe the plan, not the state. | Correct as a plan. |
| `KNOBLER-3-UPSTREAM.md` | Candidate components and license evidence, dated. | Correct as evidence. |
| `AGENTS.md` | States "The seed folder has no product code and is not a git repository until the owner runs bootstrap". True for the seed, confusing in the product repository, but `plan.py orient` and tests may depend on the wording. | Not owned by this task; flagged for the lead. |
| `IMPLEMENTATION_TODOS.md` | The ledger; authoritative. T23 shows `needs_owner`; T71 and T74 `needs_owner`. | Never edited by documentation tasks. |
| Two private strategy documents in the root of the development repository | Not linked from any public document. | Left out of the public snapshot by `scripts/publish_public.py`. |

## Contradictions and risks to resolve

1. **Claude CLI vs the product.** `adapters/` has only `ollama` and `codex`. The README states this plainly (Claude CLI: no manifest). `docs/DECISIONS.md` D-10 says Claude Code is the metered development executor; that is development, not product runtime, and the README keeps the two apart.
2. **Repository name.** D-18 names the public repository `github.com/danielhanuka/KNOBLER` and the private one `KNOBLER-dev`. `SECURITY.md` uses the public URL. Confirm that private vulnerability reporting is enabled on it, otherwise the advisory link will not work.
3. **Counts in prose.** `plan.py validate` checks "N tasks" phrases against the ledger (131). New documents avoid hard-coded counts except the ones quoted next to a date; update them when the ledger moves (README badge and status, `docs/PROGRESS.md`).
4. **Install path.** The release zip contains the Mac app; the daemon and CLI come from `cargo build`. The README documents that route. There is no packaged installer for `kn` and `knoblerd`; if the owner wants one, it is a new task.
5. **Image assets.** The README references SVG and PNG files under `docs/assets/` that another agent is producing; until they land the images are broken links (they are not checked by `plan.py validate`).

## Validation

`python3 scripts/plan.py validate` ends with 0 errors after the changes (see the commit).
