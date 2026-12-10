# Review T63 (reviewer: Sonnet 5.5)

## Reruns
- `cargo build -p knobler-mcp --bins` (own CARGO_TARGET_DIR): ok.
- `python3 integrations/mcp/external_client_verify.py --server .../knobler-mcp-server`: status PASS; independent Python client lists 6 tools, allowed call succeeds, denied `knobler.project.note` returns -32000 with audit_seq 2, kind `policy.deny.scope`, journal rows confirm; tainted egress yields `ask`.
- `cargo test -p knobler-mcp`: 5 passed, 0 failed.
- `cargo clippy -p knobler-mcp --all-targets -- -D warnings`: clean.
- `python3 scripts/plan.py scope T63`: 18 files changed, 0 out of scope.
- CHECKS.txt: `ci.sh --fast` exit 0.

## Adversarial (manual raw NDJSON to the server binary)
- Policy `approved:false`: call to an allowed tool and an unknown tool both denied (`policy.deny.approval_required`, audit_seq 1,2), Hebrew message.
- Policy expired (`expires_at` < now): both denied (`policy.deny.expired`), logged.
- Unpinned protocol revision `1999-01-01`: rejected with -32022 listing the pinned versions.
- Journal file `journal.sqlite3` created in the store, so denials persist.

## Defects
None blocking. Note (non-blocking, from report): server reads a static policy snapshot; live daemon wiring is deferred to later tasks.

VERDICT: PASS
