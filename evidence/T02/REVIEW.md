# T02 review (attempt 3, reviewer claude:sonnet; implementer codex:default)

## Accept clause 1: clean checkout builds every supported starter target
- `cargo build --workspace --quiet` -> exit 0. `python3 scripts/plan.py validate` -> `96 tasks (4 done), 103 requirements, 17 agents, 0 errors`.
- `sh scripts/ci.sh --fast` -> `ci: PASS in 2s (--fast)` (build, tests, web build/test, validate).
- Full `sh scripts/ci.sh` -> license, build, test, web, validate, contract drift, seeded-GPL selftest, advisories, perf smoke all `ok`. FAILs: `devloop selftest` (7/22 assertions; sandbox-nested supervisor writes), `swift build`/`swift test` (`swift: error: couldn't create cache file ... errno=Operation not permitted`, `sandbox-exec: sandbox_apply: Operation not permitted`). These are my review sandbox denying writes/nesting, not repo defects: **unverified** here. App targets correctly `SKIP ... BLOCKED until T03 installs Xcode`.

## Accept clause 2: CI fails on a seeded GPL dependency
- Adversarial (previous attempt's bypass): in a `git archive` copy, added path crate `rv-gpl` (license GPL-3.0-only) as `[dependencies]` of `crates/kn`, regenerated lock offline. `python3 scripts/license_check.py` -> `LICENSE VIOLATION: cargo rv-gpl 1.0.0: GPL-3.0-only`, exit 1. Previous bypass is closed.
- `python3 scripts/license_check.py --selftest` -> `license selftest: PASS (seeded GPL workspace dependency rejected)`.
- `satisfied()`: `Unicode-3.0` False, `MIT trailing` False, `GPL-3.0-only` False, `MIT AND GPL-3.0` False, `MIT OR Apache-2.0` True. Earlier parser defects fixed. (`MIT OR GPL-3.0-only` True: valid per SPDX choice; acceptable.)
- Note: `--fast` skips the license step by design; full CI runs it first and aborts.

## Accept clause 3: no shared-manifest edit to add a source file
- In a clean archive copy, added `crates/knobler-store/src/extra.rs` plus `mod extra;` in the same crate's lib.rs; no manifest touched; `cargo build --workspace --quiet` exit 0. Crates use `crates/*` glob; web uses workspace discovery; Xcode specs use directory sources.

## Other
- Scope: working tree clean; CHECKS.txt shows build/validate exit 0. Previous Cargo.toml/Cargo.lock scope mismatch is reported resolved by the implementer (`plan.py scope` not rerun by me: unverified).
- REL-05: tags absent, document set completion deferred to T05 per report; not a T02 blocker.
- Residual (non-blocking): Xcode app-build path and SwiftPM only verifiable on an unsandboxed host with Xcode (T03).

Defects: none blocking.

VERDICT: PASS
