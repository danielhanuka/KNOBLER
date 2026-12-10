# Review T09 (reviewer: claude sonnet 5.5; implementer: claude:opus, engine from codex attempt 1)

## Commands and observed output
- `cargo test -p knobler-policy` -> 8 passed, 0 failed (acceptance.rs): in-scope allow, pre-approval deny, out-of-scope deny, stale deny, resume regrant, budget/taint, journaling/check-ID reuse, tamper detection.
- `cargo clippy -p knobler-policy --all-targets -- -D warnings` -> Finished, no warnings.
- `python3 scripts/plan.py scope T09` -> `9 files changed, 0 out of scope`.
- CHECKS.txt: `ci.sh --fast` exit 0.

## Accept clause
Pre-approval write (no approval -> Deny ApprovalRequired), out-of-scope write (sibling `srcx`, `..` traversal, read-only file, relative path, other project, ungranted tool -> Deny Scope), stale approval (expired, plan digest/grants/budget/expiry/project changed after approval -> Deny Expired/ApprovalMismatch). Every case is run at both `Boundary::Dispatch` and `Boundary::Resume`; `evaluate` is stateless, so grants are re-checked on each call.
Code read of `evaluate`: project/digest mismatch, approval equality with the full plan, expiry (exclusive), capability coverage by component-wise `starts_with` with `..` and non-absolute rejected, budget overflow-safe. Order is sound. Every decision is appended to the store journal, and a reused check ID with different inputs is rejected.

## SEC-04
Tamper test rewrites kind/payload/at/entity_id in 3 rows after dropping the append-only triggers: 12/12 detected by `Store::audit_verify`. The `kn audit verify` CLI is outside T09 paths and is reported as a Request; not verified here (library level only).

## Adversarial
Read the adversarial cases in the tests (traversal, sibling prefix, relative path, empty effects, tampering with trigger dropped). I did not add new tests, because writes are limited to evidence/. No defect found.

## Notes (non-blocking)
- Symlink resolution and the worker/confinement wiring are the caller's duty (documented). "Fresh vs resumed worker" is modelled as the Boundary enum, not as real workers.
- Pairing, QUIC and STOP parts of the role description are not in this task's Work/Accept.

VERDICT: PASS
