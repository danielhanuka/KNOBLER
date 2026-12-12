<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/brand/banner-dark.svg">
  <img src="docs/assets/brand/banner.svg" alt="KNOBLER: a private, local-first, Hebrew-first engineering environment for AI coding agents" width="100%">
</picture>

**English** · [עברית](README.he.md)

![license](https://img.shields.io/badge/license-Apache--2.0-blue)
![platform](https://img.shields.io/badge/platform-macOS%20%C2%B7%20Apple%20silicon-555)
![status](https://img.shields.io/badge/status-release%20candidate-1f6feb)
![ledger](https://img.shields.io/badge/ledger-120%2F131%20tasks%20merged-2ea043)
![runtime](https://img.shields.io/badge/product%20runtime-USD%200-2ea043)
![offline](https://img.shields.io/badge/works-offline-2ea043)
![hebrew-first](https://img.shields.io/badge/UX-Hebrew--first%20RTL-6f42c1)

</div>

**KNOBLER is a private engineering environment that runs AI coding agents on your own Mac, under policy you control, and trusts none of them on their word.** You state a goal in Hebrew. KNOBLER turns it into a plan, waits for your approval of that exact plan, runs each step inside an operating-system sandbox, and lets a change land only after deterministic gates (build, tests, diff scope, an independent audit) have passed. A Rust daemon owns every piece of state; the Mac app, the web client, the iPhone app and the `kn` command line only send commands and render events. Nothing leaves your machine unless you decide it should, the product spends no money at runtime, and it keeps working with the network off.

> **Release-candidate software.** The current candidate is `phase2-rc8`. It is installed and verified by automated gates; the owner acceptance card (T23) and the final gate (G8) are still open. See [Status and roadmap](#status-and-roadmap) and the [release notes](docs/RELEASE_NOTES_phase2-rc8.md). It is not a stable release.

## Why KNOBLER

Coding agents are fast, and they are confident when they are wrong. KNOBLER is organised around four refusals that most agent tools leave to the user's discipline.

| Principle | What it means in practice |
|---|---|
| **Sovereignty** | The daemon, the journal, the memory and (optionally) the model all live on your machine. No telemetry, no mandatory cloud, no account. Provider tokens are never read, copied, stored or proxied: official, unmodified provider binaries run under your own login or not at all. |
| **Evidence over claims** | A model saying "done" is not evidence. Only the gate runner sets DONE, from a build, tests, a diff-scope check and an auditor that is independent of the implementer. Every merged task in this repository leaves a report, an independent review and the commands behind them in [`evidence/`](evidence/). |
| **Enforcement at the execution boundary** | Policy is code at the point where a process starts, not a request in a prompt. Steps run in an OS sandbox with explicit write roots and egress limits; if the sandbox cannot be applied, nothing runs. The rules are checked by external probes, not by trusting the component that enforces them. |
| **Hebrew-first** | The interface, the help and the errors are Hebrew with correct right-to-left layout and correct mixed-direction rendering of paths, code and identifiers. Code, comments and engineering documents stay in English. |

Two further rules follow from these: the product runtime budget is **USD 0** (unknown or metered billing blocks dispatch, quota errors are never retried, there is no automatic paid fallback), and **your work is preserved**: an interrupted worktree is never reverted or deleted.

<p align="center"><img src="docs/assets/readme/architecture.svg" alt="KNOBLER architecture: clients, the daemon, confined execution and provider adapters" width="100%"></p>

## See it

<!-- screens:start -->
<p align="center"><img src="docs/assets/screens/demo-plan-approve.gif" alt="Screen recording: a Hebrew goal becomes a plan, the owner approves it and the step lands" width="90%"></p>
<p align="center"><sub>Unedited screen recording of the installed <code>phase2-rc8</code> Mac app on a demo project with a local Ollama model, sped up 1.5×.</sub></p>

| | | |
|---|---|---|
| <img src="docs/assets/screens/mac-plan.png" alt="Mac app: approved plan and a pending Ask approval"><br>**Plan and Ask.** The approved revision with its digest, write scope and gate command, and an Ask before project content goes to the model. | <img src="docs/assets/screens/mac-done.png" alt="Mac app: the step completed and landed"><br>**Landed.** The gate passed and the merge queue landed the step on <code>knobler/integration</code>. | <img src="docs/assets/screens/mac-diff.png" alt="Mac app: the diff of the landed change"><br>**Diff.** Exactly what changed, including what the model did that you might not want. |

All three are screenshots of the installed app, not mockups. The web client and the iPhone app are not shown yet.
<!-- screens:end -->

## How it works

An agentic IDE flow in six moves. You are asked once, at the moment that matters, and the rest is mechanical.

<p align="center"><img src="docs/assets/readme/request-flow.svg" alt="What happens to one request, from a goal in Hebrew to a change that passed every gate" width="100%"></p>

1. **Goal.** You write what you want in Hebrew, in any client.
2. **Plan.** The Manager proposes a bounded plan: project scope, specialist roles, dependencies, the evidence that will count as success and a budget. A model from a different family critiques it before you see it. Your worktree is unchanged until you approve.
3. **Approval.** You approve a specific plan revision. The approval is bound to the plan digest, the project, the capabilities, the budget and an expiry; a stale or altered approval is refused.
4. **Execution.** Each step runs in its own Git worktree inside the OS sandbox, using the adapter you selected. Independent steps run in parallel; steps with overlapping scope are serialised.
5. **Gates.** The result is checked deterministically: build, tests, diff scope and an independent audit. Only the gate runner can mark a step DONE.
6. **Landing.** What passed lands through a merge queue that rechecks it on the up-to-date branch. What failed stays out, with its evidence saved.

At any point a client can press **STOP**. New leases are blocked, process groups are cancelled, the partial work is preserved, and a resumed run completes each step exactly once.

<p align="center"><img src="docs/assets/readme/step-lifecycle.svg" alt="The life of a step: proposed, approved, queued, running, gating, done" width="100%"></p>

<p align="center"><img src="docs/assets/readme/orchestration.svg" alt="Orchestration: Manager, specialists in separate worktrees, merge queue" width="100%"></p>

## Autonomous engineering and verification

KNOBLER is designed so that autonomy and verification grow together. The daemon can plan, dispatch parallel specialists, hand a step from one provider to another with a complete handoff package, rewind a run to any step boundary or fork it with a different instruction or model, and resume after a crash. None of that is trusted on its own account:

- **Only the gate runner sets DONE.** The auditor is independent of the implementer, and a seeded false-success claim must produce no DONE (requirement ORC-05).
- **Checkpoints are real.** Every step boundary snapshots the worktree to a hidden Git ref tied to the journal sequence, so a rewind reproduces the recorded tree hash and nothing is deleted (CORE-12).
- **Zero-cost testing.** A deterministic simulation provider replays scripted scenarios (success, false success, quota, crash after an effect), and a seeded fault-injection simulation drives the engine, so the flows are testable without spending anything (ORC-07, CORE-08).
- **Self-improvement only by proposal.** Changes to the agent harness arrive as isolated proposals that need a baseline comparison, an independent review and a rollback path (LRN-02).

<p align="center"><img src="docs/assets/readme/verification.svg" alt="Verification: build, tests, diff scope and independent audit before DONE" width="100%"></p>

Requirement IDs refer to [`docs/REQUIREMENTS.md`](docs/REQUIREMENTS.md); the state of each is generated into [`docs/TRACEABILITY.md`](docs/TRACEABILITY.md).

## Security and execution model

<p align="center"><img src="docs/assets/readme/security-model.svg" alt="Security model in layers" width="100%"></p>

- **Approvals are exact.** An approval names a plan digest, project, capabilities, budget and expiry. Writes before approval, out-of-scope writes and stale approvals are denied on fresh and resumed workers alike.
- **OS-level confinement.** Workers run in a process-tree sandbox with explicit filesystem roots and an egress allowlist, independent of Git worktrees. A diff-scope gate checks the result a second time.
- **Local endpoints fail closed.** The control socket is private (0600). The loopback gateway rejects foreign `Host` and `Origin`, DNS rebinding and unauthenticated WebSocket upgrades.
- **Untrusted content is tainted.** Text from a web page, a README, a tool output or an issue cannot mint grants or reach a privileged sink without an explicit Ask.
- **Secrets stay in the Keychain.** A secret-egress guard scans provider payloads, context packs, logs and exports; a hit becomes an Ask with a redacted preview, never a silent send.
- **Paired devices.** Phone pairing uses mutual authentication with P-256 device keys (D-17); a device can be revoked, and a revoked or replayed device fails.
- **Tamper-evident audit.** Every policy decision and state transition goes into a hash-chained journal.

An independent security audit (T93) found one critical issue: a client could mark a step done without a gate verdict. It was fixed (T117) and the probe now refuses, as recorded in [`evidence/T93/`](evidence/T93/). To report a vulnerability, see [SECURITY.md](SECURITY.md).

## Privacy and local-first

- The daemon, the SQLite journal and the attachments are on your disk. The default data root is `~/.knobler` (override with `KNOBLER_HOME`).
- **No telemetry** and **no mandatory cloud**. With the network physically off, history, evidence and a local-model run still work.
- Inference goes only to a local runtime or to an official provider endpoint; third-party hosted routers and relays are not used (SEC-10).
- On the installed release candidate the lead sampled connections during a local-model replay: peers were `127.0.0.1` only and the outbound non-loopback list was empty ([`evidence/T23/LEAD_RC8.md`](evidence/T23/LEAD_RC8.md)).
- Access from outside the home network is an explicit owner decision (D-03), not a default.

## Hebrew-first

Hebrew is the primary language of the product, and English appears inside it all the time as model names, paths and code. The rules in [`docs/HEBREW_UX.md`](docs/HEBREW_UX.md) are testable requirements: direction is decided per block from its first strong character; every inserted path, identifier or number is isolated so punctuation never jumps sides; code, diffs and terminals are always left-to-right blocks; copy and search preserve the exact logical bytes; search normalises niqqud and final letters beside the original. A shared fixture corpus and an audit checklist cover each client. The CLI itself answers in Hebrew.

## Memory and recovery

<p align="center"><img src="docs/assets/readme/memory.svg" alt="Memory: scoped, sourced, correctable" width="49%"> <img src="docs/assets/readme/recovery.svg" alt="Recovery: journal replay, STOP and resume, export and restore" width="49%"></p>

- **Journal.** An append-only, hash-chained event log in SQLite WAL. State and event are written in one transaction; recovery is replay. Large payloads are stored by content address.
- **Memory.** Scoped to a project or to you, with source, date, permissions and correction history. A correction supersedes without deleting history, and writes from untrusted sources are quarantined until validated.
- **Intent before effect.** An outbox records intent before any external effect; an effect whose outcome is uncertain pauses as `outcome_unknown` instead of repeating.
- **Backup and restore.** `kn export create --out DIR` backs up through the running service; `kn export restore --from DIR --root NEWROOT` restores offline into an empty root, verifies the export first and refuses a corrupt export or a non-empty root. Provider sign-ins and device keys are never exported; the manifest lists what to re-pair. The lead replayed this on the owner's data: 645 project events restored byte-identical, doctor clean ([`docs/RECOVERY.md`](docs/RECOVERY.md)).

## Clients

| Client | What it is for | State |
|---|---|---|
| **Mac app** (SwiftUI) | The daily driver: Hebrew conversation, plan review, diff, history, terminal, workspace | Release candidate `phase2-rc8`, ad-hoc signed |
| **Web client** | The same daemon in a local browser, served by the daemon on loopback | Built and verified in the installed-build gate |
| **iPhone app** | Approve a plan, press STOP, watch progress, revoke a device | Pairs and passes tests against the real daemon; on-device steps pending |
| **`kn` CLI** | Scripting, diagnosis (`kn doctor`), service install, backup and restore | Built |

## Supported AI providers and verification status

Providers are declarative manifests in [`adapters/`](adapters/). A manifest exists only when the billing path for the product is known to cost USD 0, and its `live` field records whether the adapter contract suite passed against the real binary on this Mac. Details and the reasons for each rejection are in [`adapters/ELIGIBILITY.md`](adapters/ELIGIBILITY.md).

| Provider | State | Selectable in this release |
|---|---|---|
| **Ollama** (local runtime) | Manifest present; live contract suite **verified** (checked 6 Dec 2026, `ollama` 0.40.21). Cloud tags (`:cloud`, `-cloud`) are blocked. | **Yes** |
| **Codex CLI** | Manifest present; live suite **not verified on this machine** (needs a recording made outside the sandbox). | No |
| **Claude CLI (Claude Code)** | No manifest. Unattended eligibility is unresolved. | No |
| Gemini CLI, Cursor Agent, Grok Build, Antigravity (`agy`), OpenCode | No manifest. Login or billing evidence is missing. | No |
| Apple Foundation Models CLI, llama.cpp, MLX | No manifest. The license is not accepted on this Mac, or the runtime is not installed. | No |

**The rule.** Only adapters that need no sign-in are selectable in this release, because KNOBLER never infers login state from credential files: reading those files would break the rule that provider tokens are never read. An adapter that needs a sign-in therefore cannot be proven eligible without an owner decision, and `kn adapter list` shows only the eligible ones. A model that is a development tool for building KNOBLER (see [How KNOBLER is built](#how-knobler-is-built)) is a separate matter from the product's runtime adapters.

## Install and quick start

**Requirements:** macOS on Apple silicon; to build, the Xcode 27 toolchain and stable Rust (plus Python 3 and Node for the full CI); [Ollama](https://ollama.com) with a local model for the one adapter that is selectable today. The release candidate was built and verified on macOS 27.2.1 with Xcode 27.2.

```bash
# 1. Get the source and build the daemon and the CLI
git clone https://github.com/danielhanuka/KNOBLER.git && cd KNOBLER
cargo build --release --locked -p knoblerd -p kn

# 2. Put the binaries in a prefix of your choice (kn finds knoblerd beside it)
PREFIX="$HOME/.local/opt/knobler/bin"
mkdir -p "$PREFIX"
cp target/release/kn target/release/knoblerd "$PREFIX/"

# 3. Install and start the login service
#    --lan is optional: it lets a paired iPhone reach the daemon on your local network
"$PREFIX/kn" service install --port 47833 --lan en0:4733

# 4. Check the service, the socket, the journal hash chain and the adapter
"$PREFIX/kn" doctor

# 5. Choose the local model, link a Git repository, and state a goal
ollama pull qwen2.5-coder:7b
"$PREFIX/kn" adapter select --adapter ollama --model qwen2.5-coder:7b
"$PREFIX/kn" project create --project P --repo /path/to/repo
"$PREFIX/kn" conversation message --project P --text 'מטרה בעברית'
"$PREFIX/kn" web --project P        # an authenticated URL for the local web client
```

`qwen2.5-coder:7b` is the model used in the release-candidate verification; any local Ollama model can be selected. Without `--lan` the daemon listens on the loopback only.

**The Mac app.** The release driver builds it from a clean, tagged tree. In your clone, tag the revision first (for example `git tag my-build`), then run `python3 packaging/apple_release.py mac --tag my-build --output packaging/dist/my-build-mac`; it produces `Knobler-my-build-macos-arm64.zip`, with checksums, an SBOM and notices. The app is **ad-hoc signed** (D-14): it is not notarised, and the first launch needs an explicit open by you (right-click, Open). Unzip into `/Applications`.

This repository is a cleaned public snapshot of the development repository's `main` (no binaries, no private research); it carries no release tags, so `main` here is `phase2-rc8` plus the changes under *Unreleased* in the [CHANGELOG](CHANGELOG.md).

**Stop, update, uninstall.** `kn service stop` stops the daemon until the next login or `kn service start`; launchd restarts it only after a crash. To update, replace `kn` and `knoblerd` in the prefix and run `kn service install` again. `kn service uninstall` unloads the agent and removes its plist; your data root (`~/.knobler`) is kept, so delete it yourself only if you mean to.

**Backup and restore** are in [`docs/RECOVERY.md`](docs/RECOVERY.md); the release and rollback runbook is [`packaging/RELEASE.md`](packaging/RELEASE.md). A first walkthrough in Hebrew is in [`docs/USER_GUIDE_HE.md`](docs/USER_GUIDE_HE.md) (draft, owner review pending).

<details>
<summary>Developing on KNOBLER</summary>

```bash
python3 scripts/plan.py orient          # where the project stands, for people and agents
cargo build --workspace --locked
cargo test --workspace --locked
bash scripts/ci.sh --installed          # full local CI plus the installed-build gate (plain shell)
python3 scripts/plan.py validate        # ledger, links, quoted counts
```

Each task's `Accept:` and `Check:` lines in the ledger are authoritative; do not invent root build or test commands. See [CONTRIBUTING.md](CONTRIBUTING.md).

</details>

## Status and roadmap

<p align="center"><img src="docs/assets/readme/status.svg" alt="Ledger status: 120 of 131 tasks merged" width="100%"></p>

The ledger ([`IMPLEMENTATION_TODOS.md`](IMPLEMENTATION_TODOS.md)) is the source of truth, and `python3 scripts/plan.py orient` prints it live. At the time of writing:

- **120 of 131 tasks are merged.**
- **Release candidate `phase2-rc8`** (development-repository commit `dd645f0`) is installed and verified by automated gates: full CI, the installed-build gate, a local-model replay of the central step, and a backup-and-restore replay on the owner's data ([`evidence/T23/LEAD_RC8.md`](evidence/T23/LEAD_RC8.md)).
- **Next, in order:** the owner acceptance card **T23** (phone approval and STOP, reading the plan and diff, relaunch and Resume, and a run with the network physically off), then **T24** (the first daily-use handoff), **T94** (final Hebrew guide and documents) and the **G8** final gate.
- **iPhone** is partly blocked on owner device steps: T71 (Hebrew voice) and the on-device passes wait for the owner.
- **Deferred by decision D-19** because they need a paid Apple membership: T74 (notifications to a locked phone) and T77 (Live Activities and lock-screen STOP). Under the fallback in D-04, the phone gets approvals and results live while the app is open and reconciles on open.
- **Open phase gates:** G3 to G6 (harness, desktop IDE, automation, mobile) remain open even though most of their tasks are merged; G8 lists IOS-06 and IOS-08 as BLOCKED by D-19.
- **Known measured misses:** the first benchmark run missed two targets (event delivery latency P04, and journal write plus fsync P05) and left many targets unverified; see [`docs/BENCHMARK_RESULTS.md`](docs/BENCHMARK_RESULTS.md).

## How KNOBLER is built

KNOBLER is itself built by many AI agents from different vendors, working in parallel, coordinated by a deterministic supervisor ([`scripts/devloop.py`](scripts/devloop.py)). The method is the product's philosophy applied to its own construction.

<p align="center"><img src="docs/assets/readme/build-method.svg" alt="How KNOBLER is built by agents under a supervisor" width="100%"></p>

| Rule | Meaning |
|---|---|
| One task, one worktree | An agent writes only inside its task's `paths` and `evidence/<ID>/`. An OS sandbox enforces it, and `plan.py scope` rechecks the diff. |
| Contract first | Build against the contract, the mock server and the sim provider, never against another agent's unfinished code. |
| Evidence over claims | Every `Accept:` clause gets the exact command and its verbatim output; anything not run is marked `unverified`. |
| Independent review | A different agent on a different model reruns everything and ends with `VERDICT: PASS`, `FAIL` or `BLOCKED`. |
| Host truth | A release is installed and driven on a real Mac under the service environment before it counts (`scripts/ci.sh --installed`). |

One instruction file, [`AGENTS.md`](AGENTS.md), is reached by every tool through its own official entry point. Every merged task leaves its trail in [`evidence/`](evidence/).

## Documentation

| Document | What it is |
|---|---|
| [`docs/VISION.md`](docs/VISION.md), [`KNOBLER-3-PLAN.md`](KNOBLER-3-PLAN.md) | The product vision and the approved plan |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), [`docs/CONTRACTS.md`](docs/CONTRACTS.md) | Components, repository layout, interfaces |
| [`docs/REQUIREMENTS.md`](docs/REQUIREMENTS.md), [`docs/TRACEABILITY.md`](docs/TRACEABILITY.md) | What each requirement means; generated state per requirement |
| [`docs/DECISIONS.md`](docs/DECISIONS.md) | Owner decisions; it wins over every other document |
| [`docs/HEBREW_UX.md`](docs/HEBREW_UX.md), [`docs/USER_GUIDE_HE.md`](docs/USER_GUIDE_HE.md) | Hebrew UX rules; the Hebrew user guide |
| [`docs/CONNECTIVITY.md`](docs/CONNECTIVITY.md), [`docs/PERFORMANCE_TARGETS.md`](docs/PERFORMANCE_TARGETS.md), [`docs/LEARNING_SYSTEM.md`](docs/LEARNING_SYSTEM.md) | Transport, targets, the learning loop |
| [`docs/PARALLEL_EXECUTION.md`](docs/PARALLEL_EXECUTION.md), [`docs/ORGANIZATION.md`](docs/ORGANIZATION.md) | The supervisor protocol; the 16 product roles |
| [`docs/RECOVERY.md`](docs/RECOVERY.md), [`packaging/RELEASE.md`](packaging/RELEASE.md) | Backup, restore and recovery; release and rollback |
| [`docs/RELEASE_NOTES_phase2-rc8.md`](docs/RELEASE_NOTES_phase2-rc8.md), [`CHANGELOG.md`](CHANGELOG.md) | What is in the release candidate; history |
| [`docs/VERIFICATION_REPORT.md`](docs/VERIFICATION_REPORT.md), [`docs/BENCHMARK_RESULTS.md`](docs/BENCHMARK_RESULTS.md) | Verification record and measurements |
| [`docs/DOCS_AUDIT.md`](docs/DOCS_AUDIT.md) | Audit of the documents themselves |
| [`SECURITY.md`](SECURITY.md), [`CONTRIBUTING.md`](CONTRIBUTING.md), [`AGENTS.md`](AGENTS.md) | Reporting, contributing, agent instructions |
| [`docs/THIRD_PARTY_NOTICES.md`](docs/THIRD_PARTY_NOTICES.md) | Third-party licenses |

## License

KNOBLER is open source under the [Apache License 2.0](LICENSE) (decision D-18). You may use it, change it and build on it, including commercially, and the license carries a patent grant from every contributor. It does **not** grant the right to use the KNOBLER name or marks: a fork needs its own name (see [`NOTICE`](NOTICE)). Third-party components keep their own licenses, listed in [`docs/THIRD_PARTY_NOTICES.md`](docs/THIRD_PARTY_NOTICES.md).

<div align="center">
<sub>Built by many agents, coordinated by a deterministic supervisor. The ledger is the truth.</sub>
</div>
