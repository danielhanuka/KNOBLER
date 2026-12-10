# KNOBLER 3.0 — Product roles and departments

Replaces the legacy 14 departments (per D-06). Designed for the deterministic supervisor: each role maps to an agent tier and a contract in the harness.

| Role ID | Name | Tier | Harness contract | Purpose | Key capabilities |
|---|---|---|---|---|---|
| MGR | Manager | deep | `harness/roles/MGR.yaml` | Hebrew goal intake, plan proposals, specialist dispatch, handoffs, routing | plan, dispatch, critique, routing |
| ARC | Architect | deep | `harness/roles/ARC.yaml` | Architecture decisions, ADRs, tech stack, cross-cutting concerns | review, decide, document |
| COR | Core Engineer | deep | `harness/roles/COR.yaml` | Daemon, engine, storage, policy, sandbox, workspace services | implement, verify, optimize |
| APL | Apple Platforms | build | `harness/roles/APL.yaml` | macOS app, iOS app, KnoblerKit, terminal, preview, accessibility | implement, test, ship |
| WEB | Web & Surface | build | `harness/roles/WEB.yaml` | Web client, Surface Kit (chat, diff, editor, DAG, Academy) | implement, test, ship |
| HEB | Hebrew UX | hebrew | `harness/roles/HEB.yaml` | Corpus, audit, typography, accessibility, voice, BiDi rules | audit, measure, fix |
| SEC | Security | deep | `harness/roles/SEC.yaml` | Policy engine, pairing, taint, remote, confinement, emergency stop | design, verify, enforce |
| PRV | Providers | build | `harness/roles/PRV.yaml` | Adapter host, sim provider, capability reporting, zero-cost rules | wrap, test, fallback |
| ORC | Orchestration | deep | `harness/roles/ORC.yaml` | Manager internals, project intelligence, routines, standing objectives | schedule, monitor, propose |
| HAR | Harness | build | `harness/roles/HAR.yaml` | Registry, compilers, departments, skills, gates, versioning | register, compile, gate |
| QA | Quality | build | `harness/roles/QA.yaml` | Gate runner, acceptance, e2e, chaos, benchmark, adversarial | test, verify, measure |
| REL | Release | build | `harness/roles/REL.yaml` | Repo scaffold, CI, toolchain, SBOM, signing, packaging, perf smoke | build, ship, audit |
| INT | Integrations | build | `harness/roles/INT.yaml` | Browser broker, GUI broker, MCP client/server, connectors | isolate, grant, verify |
| LRN | Learning | build | `harness/roles/LRN.yaml` | Compounding loop, evals, router stats, Academy, tech intelligence | evaluate, propose, promote |
| AUT | Automation | build | `harness/roles/AUT.yaml` | Browser and GUI automation brokers, sandbox backends | spawn, confine, stop |
| RNT | Runtime & Workspace | deep | `harness/roles/RNT.yaml` | PTYs, file tree, search, Git, LSP broker, project discovery | serve, index, watch |

**Total: 16 roles.** Each has a contract test that must pass before dispatch. The harness registry owns the canonical contracts; provider-native files are compiled output.

**Agent tiers:** deep (complex reasoning, architecture), build (implementation, testing), hebrew (Hebrew-first tasks), review (independent verification), light (fast, cheap). Defined in `tasks/agents.json` ladders.

**Product roles and development roles are different lists.** The 16 roles above are contracts inside the product's harness (T42). The agents that build KNOBLER use the 17 development roles in `tasks/agents.json` (lead, reviewer, release, contracts, runtime, …); a development role is vendor-neutral data whose focus travels in each task brief, and the supervisor `scripts/devloop.py` may give it to any executor in `tasks/executors.json`.
