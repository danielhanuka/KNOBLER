# KNOBLER 3.0 architecture

`KNOBLER-3-PLAN.md` is the approved decision brief. This file is the build-level architecture: components, repository layout and the decisions that sharpen the brief (ADRs). Where the two differ, this file governs and the brief says so in its amendment note. Owner decisions live only in `docs/DECISIONS.md`, which wins over this file. Candidate components are named in `KNOBLER-3-UPSTREAM.md`; none is adopted until its task records a pinned version, license inventory and target-device test.

## Components

```
Mac app (SwiftUI) ── iPhone app (SwiftUI) ── Web client
   native shell, terminal, approvals, voice, notifications
   + Surface Kit (one TS bundle: chat/markdown, diff, editor, DAG, Academy)
                │ KCP: JSON-RPC over Unix socket / loopback WS / paired TLS
┌───────────────▼────────────────────────────────────────────────┐
│ knoblerd (Rust, per-user LaunchAgent) — owns all state         │
│ gateway+pairing │ engine (pure state machine + outbox)         │
│ store (SQLite WAL journal, hash chain, CAS attachments)        │
│ policy (grants, Allow/Ask/Deny, taint) │ sandbox (host, VM)    │
│ manager (plans, routing, quota ledger, handoff, merge queue)   │
│ gates (only writer of DONE) │ context packs │ rewind and fork  │
│ harness registry+compilers │ memory │ projects │ workspace     │
│ learn (compounding, evals, router stats, Academy, intel)       │
└──┬──────────────┬───────────────┬──────────────────────────────┘
   │ adapters     │ MCP           │ brokers
 adapter kit:    tools in,       browser automation,
 manifests over  KNOBLER out     Mac GUI (isolated, Ask)
 ACP / headless;
 official CLIs, local model, sim provider, recorded replays
```

## Repository layout (scaffolded once in T02)

| Path | Owner agent | Contents |
|---|---|---|
| `contracts/`, `crates/knobler-proto/`, `fixtures/contracts/`, `tools/kcp-mock/` | contracts | JSON Schema, generated types, golden fixtures, mock server |
| `crates/knobler-store/`, `crates/knobler-memory/` | storage | journal, attachments, export, memory indexes |
| `crates/knobler-engine/`, `crates/knoblerd/`, `crates/kn/`, `crates/knobler-workspace/` | runtime | engine, daemon, CLI, PTY/files/search/Git/LSP |
| `crates/knobler-policy/`, `crates/knobler-sandbox/` | security | policy, pairing, taint, secret egress guard, remote, confinement |
| `crates/knobler-providers/`, `adapters/` | providers | adapter kit, sim provider, one manifest directory per adapter with its recorded replay |
| `crates/knobler-manager/`, `crates/knobler-projects/`, `crates/knobler-context/` | orchestration | Manager, router rules, quota ledger, project intelligence, context packs |
| `crates/knobler-harness/`, `harness/` | harness | registry, compilers, departments, skills |
| `crates/knobler-gates/`, `tests/` | qa | gate runner, acceptance, e2e, bench |
| `crates/knobler-learn/`, `academy/`, `evals/` | learning | compounding, evals, router learning, Academy, intel |
| `apps/mac/`, `apps/KnoblerKit/` | apple-mac | app shell, `Features/<Name>/` modules, shared Swift package |
| `apps/ios/` | apple-ios | app shell, `Features/<Name>/` modules |
| `web/surface/`, `web/app/`, `web/spikes/` | web | Surface Kit, web client, measured spikes |
| `fixtures/hebrew/`, `design/` | hebrew-ux | corpus, checklist, typography |
| `automation/`, `integrations/` | automation | brokers, MCP, connectors |
| `docs/`, `tasks/`, `AGENTS.md`, `CLAUDE.md`, `.agents/`, `.claude/`, `.gemini/`, `.opencode/`, `opencode.json` | lead | documents, roles and ladders, executor registry, the one instruction file and its vendor entry points |
| `scripts/` | release (after T02) | plan tooling, supervisor, local CI (`scripts/ci.sh`) |
| `evidence/<TASK>/` | every task | checkpoint, report, review, logs |

## Decisions (ADR summary)

| # | Decision | Why it is better than the earlier plan | Proven by |
|---|---|---|---|
| A1 | **Schema-first KCP.** JSON Schema is the single hand-written wire definition; Rust, Swift and TS types are generated; CI fails on drift. | The brief had three hand-kept implementations checked by shared fixtures; that catches drift late and makes every contract change a three-team edit. | T06 |
| A2 | **Mock server and sim provider before real ones.** `kcp-mock` replays scenario fixtures; the sim provider scripts success, false success, quota, crash-after-effect. | Clients no longer wait for the daemon, and the core no longer waits for provider eligibility. All suites run at USD 0, repeatedly. Parallel width rises from about 3 to more than 10. | T25, T26 |
| A3 | **Deterministic engine with seeded fault simulation.** The engine is `(state, input) → (state, effects)`; clock, I/O and randomness are injected. | "Kill the writer and look" finds some crash bugs; a seeded simulator explores thousands of interleavings and replays any failure exactly. | T08 |
| A4 | **Event journal with hash-chained audit**, state and event in one transaction, indexes derived. | Restores the tamper-evidence and replay semantics of the research that the brief reduced to "audit". | T07, T09 |
| A5 | **Only the gate runner writes DONE**; the auditor runs on a different provider when two are eligible. | The brief had a reviewer but no structural guarantee against a worker declaring success. | T31, T16 |
| A6 | **Confinement is its own component in phase 1.** Layers: policy check at the execution boundary, OS confinement of the process tree, egress allowlist, diff-scope gate. Linux VM backend is added when the Mac qualifies. | The brief stated that a worktree is not a sandbox, then scheduled no task to build one before workers run. | T27, T65 |
| A7 | **Surface Kit.** Chat/markdown, diff, editor, DAG and Academy are one offline TS bundle hosted in WKWebView on Mac and iPhone and used directly on the web. Shell, navigation, terminal, approvals, voice and notifications stay native. | Mixed Hebrew/English rendering is solved once and behaves identically on three clients; a new surface reaches all clients in one task. The cost is a host bridge and WebKit accessibility work, measured in the T34 spike before any client work. If T34 says no-go, the fallback is native renderers per client with the same corpus. | T34, T33, T51 |
| A8 | **Feature modules, generated project files, globbed workspace.** | Parallel agents never touch a shared manifest or the same Swift file, which removes the usual merge conflicts of Xcode and Cargo workspaces. | T02, T17 |
| A9 | **Phases are integration gates, not start gates.** Tasks start when their real prerequisites are met. | Harness, memory, workspace services and Academy engine can be built while the slice is being integrated; gates G3–G8 still prove each phase in order. | `plan.py waves` |
| A10 | **Taint and quarantined reader** for untrusted content, with a data channel to child agents separate from instructions. | The brief said untrusted content "cannot mint grants"; this makes it testable. | T62 |
| A11 | **MCP in both directions**, other agent protocols only with a real peer and a contract test. | Lets external agents of any vendor, including the ones that build KNOBLER, drive it under policy. | T63 |
| A12 | **Learning is evidence-gated** (see `docs/LEARNING_SYSTEM.md`): failure signatures, holdout evals, shadow and canary, rollback; exploration never spends money. | The brief had one paragraph. | T80–T83, T90 |
| A13 | **Self-hosting checkpoint.** This repository's own harness (`AGENTS.md`, `.agents/skills`, `tasks/agents.json`, `tasks/executors.json`) is the first import fixture of the harness registry and of the adapter kit; after G3, KNOBLER may orchestrate its own remaining tasks alongside the development supervisor. | Tests the harness on real work early and turns the build process into product evidence. | T13, T41 |
| A14 | **Development spend is separate from product spend.** The USD 0 rule governs KNOBLER at runtime; what development sessions may cost is decision D-01. | The brief's single budget line would forbid the build method the owner chose. | T01 |
| A15 | **Vendor-neutral development.** One instruction file (`AGENTS.md`) behind every tool's official entry point; roles are data carried in the task brief; agent CLIs are executors described as data (`tasks/executors.json`), each proven by a clean sandboxed session and confined to its own credentials; an agent inside an IDE joins by claim / submit / release (D-08). | The harness depended on one vendor: when its quota ran out, development stopped. Any logged-in tool can now continue the same task from the same evidence. | T00, T38 |
| A16 | **Adapter kit with recorded replays.** A provider adapter is a manifest over shared out-of-process plumbing, Agent Client Protocol first and the headless stream otherwise; one real session per adapter is recorded, redacted and replayed in CI. | Hand-written adapters per CLI drift silently when a CLI updates. Manifests make a new provider a data change, and replays test real protocol shapes at USD 0 between the sim provider and live runs. | T13, T66, T90 |
| A17 | **Checkpoint, rewind and fork.** Step boundaries snapshot the worktree to hidden Git refs tied to journal sequence; a run can be rewound or forked from any step, and nothing is deleted. | The deterministic journal already knows every step; exposing it gives the owner an undo for agent work and a cheap way to try another model or instruction from the same point. | T47, T56 |
| A18 | **Quota is the scheduled resource.** A quota ledger learns each plan's windows, forecasts a proposal's consumption and defers work to the next window. | At USD 0 the scarce resource is included quota, not money. Treating a quota miss as a pause wastes the owner's time; scheduling around windows uses plans fully without ever spending. | T48 |
| A19 | **Context packs.** KNOBLER builds the step's context deterministically and gives the same pack, with a digest, to whichever adapter runs it. | Each CLI gathers context its own way, which costs quota and makes results differ by provider. A measured, reproducible pack lowers tokens and makes provider switches and replays comparable. | T49 |
| A20 | **Secret egress guard.** Deterministic scanning of everything that leaves for a provider or lands in logs, evidence and export. | Keychain-only storage protects KNOBLER's own secrets, not a project's `.env` pasted into a prompt. | T68 |

## Owner decisions

Recorded only in `docs/DECISIONS.md` (D-01 onward), with dates and the tasks each one blocks. That file wins wherever a document disagrees with it.
