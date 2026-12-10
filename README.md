<div align="center">

# KNOBLER

### מנהל הנדסה פרטי לסוכני קוד — רץ על המק שלך, בעברית, ולא מאמין לאף מודל על המילה שלו

**A private, local-first, Hebrew-first platform that runs AI coding agents under policy.**<br>
You state a goal in Hebrew. KNOBLER plans it, asks for your approval, runs agents in an OS sandbox,<br>
checks their work with deterministic gates, and lands only what passed.

![status](https://img.shields.io/badge/status-release%20candidate%20on%20Mac-1f6feb)
![tasks](https://img.shields.io/badge/ledger-103%20of%20122%20tasks%20merged-2ea043)
![rust](https://img.shields.io/badge/daemon-Rust-b7410e)
![swift](https://img.shields.io/badge/clients-SwiftUI%20%C2%B7%20Web-f05138)
![local-first](https://img.shields.io/badge/local--first-works%20offline-2ea043)
![runtime](https://img.shields.io/badge/product%20runtime-USD%200-2ea043)
![hebrew-first](https://img.shields.io/badge/UX-Hebrew--first%20RTL-6f42c1)
![license](https://img.shields.io/badge/license-Apache--2.0-blue)

</div>

---

## The idea in one picture

<p align="center"><img src="docs/assets/readme/architecture.svg" alt="KNOBLER architecture: clients, the daemon, confined execution and provider adapters" width="100%"></p>

## Why it exists

Coding agents are fast, and they are also confident when they are wrong. KNOBLER is built around four refusals:

| KNOBLER refuses to… | So instead… |
|---|---|
| **trust a model's claim of success** | Only the gate runner sets DONE, from a build, tests, a diff-scope check and an independent audit. |
| **run anything unconfined** | Every step runs in an OS sandbox with explicit write roots and the network off. If the sandbox cannot be applied, nothing runs. |
| **spend money silently** | Product runtime budget is USD 0. Unknown or metered billing blocks dispatch. There is no automatic paid fallback. |
| **send your work to a cloud** | The daemon, the journal and a local model all run on your machine. No telemetry. The core works offline. |

## What happens to one request

<p align="center"><img src="docs/assets/readme/request-flow.svg" alt="What happens to one request, from a goal in Hebrew to a change that passed every gate" width="100%"></p>

A client can press **STOP** at any point. The partial work survives, and a resumed run completes each step exactly once.

## The life of a step

<p align="center"><img src="docs/assets/readme/step-lifecycle.svg" alt="The life of a step: proposed, approved, queued, running, gating, done" width="100%"></p>

## Security model

<p align="center"><img src="docs/assets/readme/security-model.svg" alt="Security model in five layers" width="100%"></p>

Enforcement is code at the execution boundary, checked by an external probe. An independent security audit of the codebase (task T93) found one critical issue, a client that could mark a step done without a gate verdict. It was fixed (T117) and retested before the audit closed.

## The clients

| Client | What it is for | State |
|---|---|---|
| 🖥️ **Mac app** (SwiftUI) | The daily driver: conversation, plan review, diff, history, terminal, workspace, Academy | Release candidate `phase2-rc4` |
| 🌐 **Web client** | The same daemon from a local browser | Built, served by the daemon on loopback |
| 📱 **iPhone app** | Approve a plan, press STOP, watch progress, revoke | Pairs and passes tests against the real daemon; device features in progress |
| ⌨️ **`kn` CLI** | Scripting, diagnosis (`kn doctor`), service install | Built |

All product text, help and errors are Hebrew-first with correct right-to-left layout. Code, comments and engineering documents are in English.

## Built by agents, under the same rules

KNOBLER is itself built by many AI agents from different vendors, working in parallel, coordinated by a deterministic supervisor. The method is the product's own philosophy applied to its construction.

<p align="center"><img src="docs/assets/readme/build-method.svg" alt="How KNOBLER is built by agents under a supervisor" width="100%"></p>

| Rule | Meaning |
|---|---|
| One task, one worktree | An agent writes only inside its task's `paths` and `evidence/<ID>/`. The OS sandbox enforces it. |
| Contract-first | Build against the contract, the mock server and the sim provider, never against another agent's unfinished code. |
| Evidence over claims | Every `Accept:` clause gets the exact command and its verbatim output. Anything not run is marked `unverified`. |
| Independent review | A different agent on a different model reruns everything and ends with `VERDICT: PASS`, `FAIL` or `BLOCKED`. |
| Host truth | A release is installed and driven on a real Mac under the service environment before it counts (`scripts/ci.sh --installed`). |

Every merged task leaves its trail in [`evidence/`](evidence/): the report, the review, and what the lead ran by hand.

## Where things stand

<p align="center"><img src="docs/assets/readme/status.svg" alt="Ledger status: 103 of 122 tasks merged" width="100%"></p>

| Milestone | State |
|---|---|
| Daemon, policy, sandbox, gates, merge queue | Merged |
| Real model end to end (local Ollama, loopback only) | Works on the installed build |
| Mac app against the real daemon | Merged; owner acceptance card pending |
| Independent security audit | Closed after the critical fix |
| iPhone: pairing, approve, STOP, revoke | Tests pass against the real daemon; on-device pass pending |
| iPhone: voice, files, notifications, Secure Enclave approvals, live terminal | Not started |
| Signed release and final exit gate | Not started |

About 97,000 lines of Rust, 21,000 of Swift and 4,600 of TypeScript, across 17 crates and three clients.

## Repository map

| Path | Purpose |
|---|---|
| `crates/knoblerd`, `crates/kn` | The daemon and its command-line client |
| `crates/knobler-engine`, `-manager`, `-store`, `-workspace` | Dispatch, planning, the journal, Git worktrees |
| `crates/knobler-policy`, `-sandbox`, `-gates` | Approvals and pairing, OS confinement, verification gates |
| `crates/knobler-providers`, `adapters/` | Provider adapters and their manifests |
| `crates/knobler-learn`, `-memory`, `-context`, `-mcp` | The learning loop, memory, context building, MCP |
| `apps/mac`, `apps/ios`, `apps/KnoblerKit` | SwiftUI clients and their shared kit |
| `web/` | The web client |
| `docs/` | Requirements, architecture, contracts, decisions, Hebrew UX, the user guide |
| `IMPLEMENTATION_TODOS.md` | The task ledger for the whole product |
| `scripts/plan.py`, `scripts/devloop.py`, `scripts/ci.sh` | Plan tooling, the supervisor, local CI |
| `evidence/` | The report, review and lead notes of every task |
| `tests/installed/` | The installed-build gate |

Good places to start reading: [`docs/VISION.md`](docs/VISION.md), [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), [`docs/REQUIREMENTS.md`](docs/REQUIREMENTS.md), [`docs/DECISIONS.md`](docs/DECISIONS.md) and [`AGENTS.md`](AGENTS.md).

## Build and run

Requirements: macOS on Apple silicon, Rust, Python 3, Node, and Xcode for the apps. [Ollama](https://ollama.com) is optional and gives you a local model.

```bash
# Where the project stands, for people and for agents
python3 scripts/plan.py orient

# Build and test the daemon and the CLI
cargo build --workspace --locked
cargo test --workspace --locked

# Full local CI, plus the installed-build gate (run in a plain shell)
bash scripts/ci.sh --installed

# Run the daemon and check it
target/debug/knoblerd --root ~/.knobler --port 47833
target/debug/kn doctor
```

To install it as a login service, and to let a paired iPhone reach it on your local network:

```bash
kn service install --lan <your-mac-lan-ip>:4733
```

## Working on it with an agent

One instruction file, [`AGENTS.md`](AGENTS.md); every tool reaches it through its own entry point.

| Tool | Entry point |
|---|---|
| Claude Code | `CLAUDE.md` (imports `AGENTS.md`), `.claude/skills/` |
| Codex CLI, Cursor | `AGENTS.md`, `.agents/skills/` |
| OpenCode | `AGENTS.md`, `opencode.json`, `.opencode/` |
| Gemini CLI | `.gemini/settings.json` → `AGENTS.md` |
| Anything else | Tell it: "read `AGENTS.md`". It needs a shell with Python 3 and git. |

```bash
python3 scripts/devloop.py doctor                 # which agent CLIs are installed and proven
python3 scripts/devloop.py selftest               # zero-cost dry run of the whole harness
python3 scripts/devloop.py claim ID --as NAME     # take one task in its own worktree
python3 scripts/devloop.py submit ID              # run the checks and queue an independent review
```

## Principles that are never traded away

- The daemon owns all state. Clients send commands and render events.
- Only the gate runner sets DONE.
- Product runtime spends USD 0.
- Official, unmodified provider binaries only, under the owner's own login. Provider tokens are never read, copied, stored or proxied.
- Dependencies are MIT, BSD, ISC, Apache-2.0, CC0 or Zlib, pinned, with notices in [`docs/THIRD_PARTY_NOTICES.md`](docs/THIRD_PARTY_NOTICES.md).
- No telemetry and no mandatory cloud.
- User work is preserved: an interrupted worktree is never reverted or deleted.
- Secrets live in the Keychain, never in config, logs, fixtures or evidence.

## License

KNOBLER is open source under the [Apache License 2.0](LICENSE). You may use it, change it and build on it, including commercially. The license includes a patent grant from contributors. It does not grant the right to use the KNOBLER name or marks: a fork needs its own name (see [`NOTICE`](NOTICE)).

Third-party components keep their own licenses, listed in [`docs/THIRD_PARTY_NOTICES.md`](docs/THIRD_PARTY_NOTICES.md).

---

<div align="center">
<sub>Built by many agents, coordinated by a deterministic supervisor. The ledger is the truth.</sub>
</div>
