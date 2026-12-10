# Report T36

1. Task T36, branch `task-T36`, base revision `ae7cc3c`, Claude Code, Claude Sonnet 5.5 (attempt 3). A read-only web-fetch subagent was used once for upstream licence pages.
2. Environment: Mac15,6 (Apple M3 Pro), macOS 27.2.1 build 26B131, rustc and cargo 1.100.1. iroh 1.6.0, iroh-relay 1.6.0, boringtun 0.7.1.
3. Acceptance

**Clause:** `evidence/T36/ADR.md` picks a provisional default and fallback from analysis and LAN and loopback measurements, plus an owner procedure (NAT, cellular, battery) taken at T73.

Commands:

```
CARGO_TARGET_DIR=${TMPDIR}t36-spike-target cargo build --release --offline   # in evidence/T36/spike
t36-link-spike 127.0.0.1
t36-link-spike <en0 IPv4>
ping -c 100 -i 0.2 <wifi gateway>
```

Output, loopback (`measure-loopback.txt`):

```
$ t36-link-spike 127.0.0.1
bind=loopback connects=30 round_trips=200 request=1024B reply=256B profile=release
iroh-direct: selected path = ip
iroh-direct: cold bind+connect               n=30   min=3.981 median=4.218 p95=6.479 max=26.615 ms
iroh-direct: cold bind+connect+approval      n=30   min=4.239 median=4.492 p95=7.053 max=27.165 ms
iroh-direct: warm approval round trip        n=200  min=0.069 median=0.101 p95=0.138 max=0.273 ms
iroh-direct: unpaired key handshake=accepted request_served=false
iroh-relay-only: selected path = relay
iroh-relay-only: cold bind+connect           n=30   min=5.376 median=6.652 p95=6.944 max=11.654 ms
iroh-relay-only: cold bind+connect+approval  n=30   min=6.074 median=7.243 p95=7.747 max=12.303 ms
iroh-relay-only: warm approval round trip    n=200  min=0.098 median=0.215 p95=0.377 max=0.593 ms
iroh-relay-only: relay->client bytes=868593 control(sender public key visible)=true plaintext_marker_visible=false
iroh-relay-only: unpaired key admitted by relay within 3 s=false
iroh-relay-then-direct: selected path = ip
iroh-relay-then-direct: cold bind+connect    n=30   min=5.338 median=6.304 p95=6.713 max=6.720 ms
iroh-relay-then-direct: cold bind+connect+approval n=30   min=5.964 median=6.906 p95=7.375 max=7.501 ms
iroh-relay-then-direct: warm approval round trip n=200  min=0.063 median=0.103 p95=0.131 max=0.214 ms
iroh-relay-then-direct: until direct path selected n=30   min=7.911 median=8.982 p95=9.703 max=9.727 ms
wireguard(boringtun): handshake              n=30   min=0.235 median=0.254 p95=0.298 max=0.338 ms
wireguard(boringtun): datagram round trip    n=200  min=0.024 median=0.068 p95=0.078 max=0.097 ms
exit=0
```

Output, bound to the en0 address (`measure-lan-interface.txt`):

```
$ t36-link-spike <en0 IPv4>   # same host: the kernel routes this over lo0
bind=lan-interface connects=30 round_trips=200 request=1024B reply=256B profile=release
iroh-direct: selected path = ip
iroh-direct: cold bind+connect               n=30   min=3.883 median=3.983 p95=4.328 max=25.807 ms
iroh-direct: cold bind+connect+approval      n=30   min=4.097 median=4.208 p95=4.626 max=26.038 ms
iroh-direct: warm approval round trip        n=200  min=0.067 median=0.103 p95=0.135 max=0.311 ms
iroh-direct: unpaired key handshake=accepted request_served=false
iroh-relay-only: selected path = relay
iroh-relay-only: cold bind+connect           n=30   min=5.244 median=6.711 p95=7.114 max=7.118 ms
iroh-relay-only: cold bind+connect+approval  n=30   min=5.574 median=7.344 p95=7.700 max=7.770 ms
iroh-relay-only: warm approval round trip    n=200  min=0.067 median=0.173 p95=0.327 max=0.526 ms
iroh-relay-only: relay->client bytes=868580 control(sender public key visible)=true plaintext_marker_visible=false
iroh-relay-only: unpaired key admitted by relay within 3 s=false
iroh-relay-then-direct: selected path = ip
iroh-relay-then-direct: cold bind+connect    n=30   min=5.469 median=6.670 p95=7.111 max=7.322 ms
iroh-relay-then-direct: cold bind+connect+approval n=30   min=5.992 median=7.326 p95=7.801 max=7.915 ms
iroh-relay-then-direct: warm approval round trip n=200  min=0.066 median=0.100 p95=0.139 max=0.234 ms
iroh-relay-then-direct: until direct path selected n=30   min=7.263 median=9.506 p95=9.977 max=10.226 ms
wireguard(boringtun): handshake              n=30   min=0.257 median=0.267 p95=0.284 max=0.370 ms
wireguard(boringtun): datagram round trip    n=200  min=0.036 median=0.063 p95=0.067 max=0.072 ms
exit=0
```

Output, Wi-Fi link (`measure-wifi-link.txt`):

```
# route to own en0 address:
  interface: lo0
$ ping -c 100 -i 0.2 <wifi gateway>
--- <gateway> ping statistics ---
100 packets transmitted, 100 packets received, 0.0% packet loss
round-trip min/avg/max/stddev = 2.774/4.292/16.470/2.590 ms
$ ping -c 100 -i 0.2 -s 1200 <wifi gateway>
--- <gateway> ping statistics ---
100 packets transmitted, 100 packets received, 0.0% packet loss
round-trip min/avg/max/stddev = 2.968/3.912/14.020/1.316 ms
```

Owner procedure probe, self-test against fake responders (`nat-check-selftest.txt`):

```
$ python3 -I nat_check_selftest.py nat_check.py <en0 IPv4>
delta=0 exit=0
result: endpoint-independent mapping (hole punching is plausible)
external port equals local port: False
mapped address is in 100.64.0.0/10: False
delta=1 exit=0
result: destination-dependent mapping (expect relay)
external port equals local port: False
mapped address is in 100.64.0.0/10: False
```

Result:
- Default, fallback, analysis, loopback measurements, owner procedure: **pass**.
- "LAN measurements": **partial**. What was measured is the real Wi-Fi link (ICMP only) and a same-host run bound to the LAN address, which stays on `lo0`. QUIC between two devices on a LAN is **unverified**: no second host was available. It is step B of the owner procedure. The reviewer should judge whether this meets the clause.

NET-01 (Approval and STOP over cellular; relay sees only ciphertext; no third-party account): cellular Approval and STOP **unverified** (T73). Relay ciphertext checked on one host only (see the output above). No account was used.

**CI fix (from CHECKS.txt):** `real_project_corpus_false_positive_rate_reported` counted seeded fake secrets in other crates' test code (T12, T13, T44) as false positives. It now skips `tests/` directories and `tests.rs` under `crates/`, as it already skipped this crate's tests. Thresholds are unchanged. Trade-off: test code no longer contributes to the false-positive corpus.

```
$ cargo test -p knobler-policy --test redact_acceptance real_project -- --nocapture
real-project corpus: files=173 lines=37198 bytes=1375182 files_with_fp=0 findings=0 fp_rate_files=0.0000% fp_per_1k_lines=0.0000
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.03s
$ sh scripts/ci.sh --fast
ci: ok   cargo build (1s)
ci: ok   cargo test (61s)
ci: ok   web build (1s)
ci: ok   web test (0s)
ci: ok   plan validate (0s)
ci: PASS in 63s (--fast)
$ python3 scripts/plan.py scope T36
3 files changed, 0 out of scope
```

(The scope command ran before this report was written.)

4. Fixture hashes: no fixtures. Harness at measurement time (sha256):
   e9d5cc78466d6461d28b39c43db63749281d5d228ea08c79c2c20eab34781209  Cargo.lock
   fac5bd99105099870664ebcb98330e9dae2a07176eeca11720fb0a878478ca46  Cargo.toml
   fa12fa9b48941754b0a1fe9040ce505edca00390373c9e4d22b5faa52cb14062  src/main.rs
   3dfc32b98b2da87bf7f83885cb921d482a21ccc34fef03703192626e05814754  nat_check.py
   92ad6636d5f6b9ce512e11f190e449c63db2bb40832c1807947df5010c2ebd22  nat_check_selftest.py
5. Files added or changed
   - `crates/knobler-policy/tests/redact_acceptance.rs` — skip test code in the false-positive corpus.
   - `evidence/T36/ADR.md` — decision, measurements, comparison, licences, owner procedure.
   - `evidence/T36/spike/` — throwaway harness (own workspace, pinned lockfile), NAT probe and its self-test.
   - `evidence/T36/measure-*.txt`, `environment.txt`, `nat-check-selftest.txt` — raw results.
   - `evidence/T36/CHECKPOINT.md`, `REPORT.md`.
6. Requests (nothing outside the task paths was written)
   - Owner, before T73: the iroh tree needs `Unicode-3.0` (`icu_*`, `unicode-ident`) and `CDLA-Permissive-2.0` (`webpki-roots`), neither on the allow-list. Allow them or reject iroh.
   - Owner: is there an existing publicly reachable server for the relay (D-01, D-03)?
   - Security, T28 follow-up: `crates/knobler-policy/src/pairing/identity.rs` models the phone's Secure Enclave approval key as Ed25519 (`se: DeviceKey`). To my knowledge the Secure Enclave holds only P-256 keys (not verified here). If so, real device approvals cannot work as written. Needs its own task before on-device pairing.
   - Lead: `docs/CONNECTIVITY.md` says Headscale is MIT; its LICENSE is BSD-3-Clause. Its "Owner decisions needed" table also uses D-02 to D-04 for questions that should be checked against `docs/DECISIONS.md`.
   - Lead: `python3 scripts/license_check.py` (full CI, not `--fast`) fails on the existing product tree, independently of this task: `MIT/Apache-2.0` style expressions, `unicode-ident`, and missing notices.
   - MEMORY: the redaction false-positive test scans other crates; seeded secrets belong in `tests/` or `tests.rs`, or the policy test fails.
7. Open risks and next action
   - Hole punching, CGNAT, cellular, battery and iOS compilation of iroh are all unverified; the decision is provisional until T73.
   - iroh accepts any key at the handshake; T73 must enforce the pairing registry.
   - The Network Extension entitlement on a Personal Team is unverified (the fetched Apple table did not show its check marks).
   - Next: supervisor checks and independent review.
