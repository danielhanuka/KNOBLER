# Interface contracts

These are the contracts agents build against. The normative form is the JSON Schema produced by T06 under `contracts/`; until then this file is normative. A change after the `kcp-v0-frozen` tag follows the contract-change protocol in `docs/PARALLEL_EXECUTION.md`.

## KCP (client ↔ daemon)

JSON-RPC 2.0. Transports: user-scoped Unix socket (native tools), authenticated loopback WebSocket (web), TLS with mutual device keys (paired phone).

Every command carries:

| Field | Rule |
|---|---|
| `op_id` | Client-generated; resubmitting the same `op_id` returns the first result and causes no second effect |
| `project_id` | Stable project identity; the daemon rejects a command for a project outside the session's grant |
| `expected_rev` | Revision of the entity being changed; mismatch returns `stale_revision` with the current revision |
| `schema` | KCP major.minor; the daemon refuses an unknown major and ignores unknown optional fields |

Every event carries `seq` (monotonic per data root), `project_id`, `entity`, `rev`, `kind`, `at`, `causation_op_id` and `prev_hash`. A client subscribes with `from_seq`; if the sequence is beyond retention the daemon answers `snapshot_required`. State change and event commit in one transaction.

Command families (v0): `project.*`, `conversation.*`, `plan.propose|approve|reject|revise`, `run.start|stop|resume|rewind|fork`, `step.*`, `approval.answer`, `device.pair|revoke`, `export.*`. Later families are additive: `workspace.*` (T52), `harness.*` (T40), `memory.*` (T43), `quota.*` (T48), `context.*` (T49), `media.*` (T75), `academy.*` (T83), `proposal.*` (T80).

`run.rewind(step)` returns a run to the snapshot taken at that step boundary; `run.fork(step, changes)` starts a new run from it in a new worktree with a changed instruction, provider or model. Both are journaled commands with `op_id` and `expected_rev`; neither deletes the original run, its worktree snapshot or its evidence (CORE-12).

Errors are typed: `stale_revision`, `not_authorized`, `policy_denied`, `budget_blocked`, `quota_exhausted`, `outcome_unknown`, `provider_unavailable`, `snapshot_required`, `invalid`. User-facing text for each exists in Hebrew.

Task states: `proposed → approved → running → verifying → done | failed | stopped | outcome_unknown`. Only the gate runner performs `verifying → done`.

## ProviderAdapter (daemon ↔ out-of-process adapter)

`capabilities()` · `health()` · `quota_status()` · `start_session(spec)` · `send(turn)` · `stream_events()` · `cancel()` · `resume(session_ref)`.

- `capabilities` declares auth modes, billing path (`included`, `metered`, `unknown`), tools, cancel and resume support, version and evidence timestamp. `metered` or `unknown` blocks dispatch at zero budget.
- Grants are sent on every `start_session` and every `resume`; an adapter never inherits a previous sandbox selection.
- Quota and usage-limit conditions are typed events and are never retried by the adapter.
- An adapter launches only the provider's official binary under the owner's login. It never opens, copies or forwards credential or session files.
- The sim provider implements the same contract from scenario files and is the reference for the adapter contract suite.
- **Adapter manifest (ORC-13).** An adapter is data over the shared adapter kit: `binary`, `version_probe`, `transport` (`acp` where the official binary offers the Agent Client Protocol, else `headless-json`), command-line templates for start and resume, capability map, billing evidence, quota and auth signatures, session-store paths it may write and credential paths only it may read. `tasks/executors.json` in this repository is the first fixture of that shape.
- **Recorded replay.** One real session per adapter, made within included quota, is passed through the secret egress guard and stored as a fixture. The replay provider plays it back through the same contract; the contract suite runs live and from recordings, and a recording that no longer parses after a CLI upgrade blocks that version.
- **Quota events** carry the window name and reset time when the provider states them; the quota ledger (ORC-11) learns windows from these events and receipts, and exposes `quota.status` and a forecast inside every plan proposal.
- **Context pack (ORC-12).** `start_session` and `send` may carry a pack: ranked file and symbol excerpts, prior decisions, failing evidence, each item with provenance and taint, plus the pack digest that the receipt records. Every adapter receives the same pack for the same step.

Handoff package (provider switch, ORC-04): approved plan and digest, diff, artifacts, public transcript, receipts, open questions, effective harness manifest digest.

## SandboxProvider

`create(profile)` · `exec(cmd, grants)` · `snapshot()` · `restore()` · `destroy()`. A profile lists filesystem roots (read, write), network destinations, allowed commands and Git operations, and expiry. Backends: `host` (T27), `vm` (T65). Every backend passes the same forbidden-action suite.

## Policy and gates

`PolicyDecision = Allow | Ask(request) | Deny(reason)`, each appended to the hash-chained audit log with the plan digest and grant set that produced it. Values from web, files and tool output carry a taint tag; a tainted value reaching shell, network egress, credential store or `git push` yields `Ask`.

Secret egress guard (SEC-13): every provider payload, context pack, attachment, log line, evidence file and export passes a deterministic scanner. An outbound hit yields `Ask` with a redacted preview; logs, evidence and export are redacted in place. The guard is code at the boundary and cannot be disabled by a model, a skill or imported text.

`Gate { name, run(evidence) → Pass | Fail(reason) }`. Required gates per task come from the approved plan: every plan step carries an executable acceptance command or an explicit manual-evidence marker. Built-in: `test`, `build`, `lint`, `diff_scope`, `auditor`. A gate failure creates a failure record (LRN-01). Results of parallel specialists land through a merge queue that brings each one up to date with the integration branch and reruns its gates first (ORC-03); in a race (ORC-10) the first result to pass every gate becomes DONE and the others are kept as alternatives.

## Harness manifest

Portable source of truth under `~/.knobler/harness/` and `<project>/.knobler/`: `AGENTS.md`, `skills/<id>/SKILL.md`, `policies/*.yaml`, `hooks/`, `agents/`, `templates/`, `tests/`, `decisions/ADR-*.md`, `failures/*.md`. The effective manifest is the ordered merge of global and project entries; its digest is pinned in each dispatch receipt. Compilers render provider-native files at session start and report every constraint the adapter cannot enforce.

Skills use the open Agent Skills layout (`skills/<id>/SKILL.md` with `name` and `description` front matter), so the same directory is read natively by the agent CLIs that support it; this repository's `.agents/skills/` is the first import fixture.

Product roles: the 16 roles of `docs/ORGANIZATION.md` (D-06). Each contract states purpose, inputs, outputs, capabilities, required gates and a contract test.

## Surface Kit host bridge

A surface receives KCP events and emits KCP commands through one message channel supplied by the host (WKWebView message handler or web socket). It has no network access of its own, loads no remote resource and stores no state beyond view state. Hosts supply locale, theme, text size and accessibility settings.

## Evidence record

`evidence/<TASK>/CHECKPOINT.md` is updated during the work so that any agent can resume it. `evidence/<TASK>/REPORT.md` (implementer) and `evidence/<TASK>/REVIEW.md` (reviewer) each state: commit, environment (hardware, OS, toolchain), commands or device steps, observed output, fixture hash where used, verdict, open risks. Screenshots and logs sit beside them. Anything not run is written as `unverified`. Exact formats: `.agents/skills/task-evidence/SKILL.md`.
