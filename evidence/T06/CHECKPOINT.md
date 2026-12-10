# Checkpoint T06 — 2026-12-06 — Codex GPT-6
## Done
- Added the v0 schema, deterministic generator and generated Rust, Swift and TypeScript types.
- Rust, Swift and TypeScript round-tripped the same 18 fixtures. The Rust scenario verified stale revision, idempotency and exact replay. TypeScript checked both scenarios against the relevant schema definitions.
- The existing CI hook rejected a seeded change in generated TypeScript with exit 1. Restored the file and confirmed generator check passes.
- Probed the compatibility tag. The tag does not exist yet.
## Next
- Supervisor integration and freeze tagging after independent review.
## Decisions
- Use a dependency-free Rust codec to preserve the workspace lock and dependency inventory.
- Supply scenarios in T06. The network mock is assigned to T25.
## Open questions / blockers
- The supervisor must apply the freeze tag to the integrated revision.
- Swift's xcrun cache write was denied. Swift still compiled and ran the round-trip test successfully.
## How to verify what is done
- `bash contracts/check.sh` runs all contract suites with the required toolchains.
- `bash contracts/generate.sh --check` compares generated files byte-for-byte.
- `git rev-parse --verify refs/tags/kcp-v0-frozen` resolves the freeze tag after integration.
- review done: PASS
