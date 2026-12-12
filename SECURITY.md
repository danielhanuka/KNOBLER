# Security policy

## Reporting a vulnerability

Please report vulnerabilities **privately**. Do not open a public issue or pull request for a security problem.

Use GitHub private vulnerability reporting: on the repository page open **Security**, then **Report a vulnerability** (`https://github.com/danielhanuka/KNOBLER/security/advisories/new`). Include the affected revision or tag, what an attacker can do, and the smallest reproduction you have. Do not include real credentials, provider tokens or personal data.

KNOBLER is a single-owner project and is currently a release candidate (`phase2-rc8`). There is no service-level agreement; reports are read by the owner and the lead, and a fix is tracked as a ledger task with its own evidence, like any other change.

## Supported versions

Only the latest release candidate and `main` are considered. There is no stable release yet.

## Security model in brief

The full model is in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), [`docs/CONNECTIVITY.md`](docs/CONNECTIVITY.md) and the SEC requirements in [`docs/REQUIREMENTS.md`](docs/REQUIREMENTS.md).

- The daemon (`knoblerd`) owns all state. Clients send commands and render events.
- Enforcement is code at the execution boundary, checked by external probes. Worker steps run in an OS sandbox with explicit write roots and egress limits; if the sandbox cannot be applied, nothing runs.
- An approval is bound to an exact plan digest, project, capabilities, budget and expiry.
- Only the gate runner sets DONE; a model's claim of success is not evidence.
- Local endpoints fail closed: private Unix socket, loopback gateway that rejects foreign `Host` and `Origin`, DNS rebinding and unauthenticated WebSocket upgrades.
- Untrusted content is tainted and cannot mint grants. A secret-egress guard scans outbound payloads.
- Provider tokens are never read, copied, stored or proxied; secrets live in the Keychain. No telemetry, no mandatory cloud.
- Paired devices use mutual authentication (P-256 keys) and can be revoked.
- The journal is an append-only, hash-chained log; tampering is detectable.

An independent audit (T93) found one critical issue, a client able to mark a step done without a gate verdict. It was fixed in T117 and the probe now refuses. See [`evidence/T93/`](evidence/T93/).

## In scope

- Sandbox or scope escapes: a step writing outside its roots, reaching an unlisted host, or touching credential stores.
- Approval bypass: acting without, before, or beyond an approval; stale or replayed approvals; a client setting DONE without a gate verdict.
- Local endpoint weaknesses: socket permissions, Host/Origin checks, DNS rebinding, WebSocket authentication, pairing and device revocation.
- Secret leakage into config, logs, evidence, exports, provider payloads or context packs.
- Journal integrity: undetected tampering, lost or duplicated effects after a crash.
- Backup and restore handling (for example, permissions of a restored root).
- Supply chain: a dependency outside the license allowlist, or a shipped binary or asset that does not match its recorded digest.

## Out of scope

- Vulnerabilities in third-party provider CLIs or in Ollama itself; report those upstream.
- Attacks that need prior full control of the owner's Mac account, or physical access to an unlocked machine.
- Findings in the development supervisor's own tooling that cannot affect an installed build, unless they let an agent escape its task scope.
- Ad-hoc signing and the absence of notarization: this is a documented decision (D-14), not a vulnerability. The first launch is explicit by design.
- Deferred capabilities (locked-phone notifications, Live Activities; decision D-19) that do not exist yet.
- Denial of service by the owner against their own machine, and reports without a reproduction.
