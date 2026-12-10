# Review T11 (attempt 1, reviewer claude:sonnet; implementer claude:opus)

## Commands rerun
- `CARGO_TARGET_DIR=/tmp/t11rev-target cargo build --offline -p knoblerd -p kn` -> ok.
- `cargo test --offline -p knoblerd -p kn -- --nocapture` -> exit 0; acceptance test `clients_reconnect_probes_fail_closed_and_doctor_names_faults` ok, all other suites ok. CHECKS.txt (ci --fast) also exit 0.

## Accept clauses
1. Disconnect/reconnect, one service, persistent data: observed `second instance: exit Some(75)`, `ws resumed after forced disconnect from_seq 2: [3, 4]`, `ws reconnected after daemon restart, live seq 5`. PASS. (Logout/login: T30, unverified, as the brief states.)
2. Cross-origin / DNS-rebinding: observed 421 (evil Host, no port, missing), 400 (duplicate Host), 403 (foreign/null/missing Origin on upgrade), 401 (no/forged session), 101 only with valid session; cross-project subscribe and local method refused (`not_authorized`). PASS.
3. `kn doctor` names a seeded fault: observed Hebrew output with next step for service down, socket 0666, journal tamper, crashing adapter; healthy exit 0. PASS.

## Adversarial (my own, real binaries, temp root /tmp/t11rev-root)
- Socket mode `srw-------`, root `drwx------`, lock file 0600.
- `Host: evil.com` -> 421; `Host: <ip:port>.evil.com` -> 421; correct Host without session -> 401.
- Upgrade with `Origin: http://evil.com` -> 403; own Origin without session -> 401.
Matching is exact-string against an allowlist (gateway.rs), not prefix/substring.

## Defects
None blocking. Note: `kn` covers the command families in the CLI help (KCP families return `policy_denied` when unwired, per report); acceptable for this task.

VERDICT: PASS
