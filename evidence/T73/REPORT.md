# Report T73

1. Task T73, branch `task-T73`, resumed at `555ba09d83d40b3a98faf58dd269f3f78cba32c2` (attempt 1 plus supervisor checks). Merge-base with main: `918deda7742149c1f2f6e456afb0562afc8b233b`. Tool Grok 4.7. No commit.

2. Environment: Apple arm64, macOS 27.2.1 (build 26B131), rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05).

3. Acceptance

### Task Accept

Clause: off-LAN approval and STOP work over cellular; stolen-phone, replay and approval-spoofing drills pass; a relay operator sees only ciphertext. Until T03 lands, two local processes play the Mac and the phone; the on-device check is accepted at T24.

Command:

```
CARGO_TARGET_DIR=/tmp/t73-target cargo test -p knobler-policy --offline
```

Output (remote suite and the new certificate tests, verbatim; the process exited 0). Other suites in the same run also passed: acceptance 8, injection 2, pairing 11, redact 6, review_fixes 3, triage 4, doc-tests 0. The lib suite was 3 passed, including one pre-existing taint test.

```
     Running unittests src/lib.rs (/tmp/t73-target/debug/build/knobler-policy/f3eea5c0f233a44a/out/knobler_policy-f3eea5c0f233a44a)

running 3 tests
test remote::pipe::tests::planted_prefix_is_not_the_device_key ... ok
test taint::tag::tests::concat_propagates_taint_and_tokens_have_no_whitespace ... ok
test remote::pipe::tests::issued_certificate_exposes_its_subject_key ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
```

```
     Running tests/remote.rs (/tmp/t73-target/debug/build/knobler-policy/2addfdb025ff92e4/out/remote-2addfdb025ff92e4)

running 11 tests
test direct_listener_refuses_unauthenticated_public_bind ... ok
test expired_trust_fails_closed ... ok
test approval_spoofing_fails ... ok
test replayed_message_and_ciphertext_fail ... ok
test direct_path_is_chosen_when_both_are_configured ... ok
test relay_carries_approval_and_stop_as_ciphertext ... ok
test relay_drops_unauthenticated_bytes ... ok
test stolen_phone_revoke_fails_closed ... ok
test relay_rejects_a_role_claimed_by_the_wrong_device ... ok
test two_processes_approve_and_stop_over_the_relay ... ok
test off_lan_requires_an_owner_decision ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.13s
```

Result: pass for the two-local-process stand-in. The relay path is the off-LAN stand-in because loopback is an approved LAN. Real cellular radio, NAT, CGNAT, QUIC hole punching and battery were not run: unverified. Face ID is T24; `sign_approval(..., biometric: true)` is the pairing stand-in.

The relay capture in `relay_carries_approval_and_stop_as_ciphertext` and `two_processes_approve_and_stop_over_the_relay` contains the phone's Ed25519 public key (the unencrypted hello) and does not contain `KNOBLER-T73-PLAINTEXT-MARKER`. Approval and STOP bytes are AES-256-GCM. The operator therefore sees endpoint public keys and ciphertext, not the command text.

Attempt 2, after `CHECKS: FAIL`: the failing test is `knobler-sandbox` `portable_workload_runs_in_the_vm_with_egress_allowlist`. The hostagent log says it did not receive a `running` status. That crate is not in T73's write paths, and this session did not change it. See Requests.

### SEC-06

Clause: Revoked device fails; replayed message fails; stolen-phone and approval-spoofing drills pass. Off-LAN transport only by explicit owner decision. Mutual authentication includes expiry.

Command: the same `cargo test` as above. Deciding lines:

```
test replayed_message_and_ciphertext_fail ... ok
test approval_spoofing_fails ... ok
test stolen_phone_revoke_fails_closed ... ok
test expired_trust_fails_closed ... ok
test off_lan_requires_an_owner_decision ... ok
test direct_listener_refuses_unauthenticated_public_bind ... ok
test relay_rejects_a_role_claimed_by_the_wrong_device ... ok
test remote::pipe::tests::planted_prefix_is_not_the_device_key ... ok
```

Result: pass. A revoked phone is rejected before the approval is dispatched, and a later session fails at the hello. The journal refusal is computed before that hello is parsed. Replayed application bytes return `Replayed`. Replayed relay ciphertext returns `Rejected`. Biometric-absent, device-key, wrong-digest and unsigned approvals are rejected, and a second use of one Secure Enclave signature returns `Replayed`. Trust at its expiry instant returns `Expired` and does not stop the run gate. `device.off_lan` false refuses the relay even when the phone's local pin claims off-LAN. A direct bind of `0.0.0.0`, `::` or a multicast address returns `PublicBind` and does not listen. A public address without the owner flag returns `OffLanDenied`. A phone key that claims a Mac relay role, or a Mac key that claims a phone role, is dropped and is not copied. A certificate that plants a pinned key outside subjectPublicKeyInfo is not treated as that device.

### NET-01

Clause: Approval and STOP work over cellular; relay operator sees only ciphertext; no third-party account required. Direct path first, owner-hosted blind relay fallback.

Command: the same `cargo test` as above. Deciding lines:

```
test direct_path_is_chosen_when_both_are_configured ... ok
test relay_carries_approval_and_stop_as_ciphertext ... ok
test two_processes_approve_and_stop_over_the_relay ... ok
test relay_drops_unauthenticated_bytes ... ok
```

Result: pass for the stand-in. Direct wins when the listener is up. When that socket is closed and the owner allowed off-LAN, approval and STOP complete over the owner relay, and the in-process `RunGate` stops. Two OS processes (`link-mac`, `link-phone`) do the same; the test process hosts the relay. Raw TCP and an unpaired device do not enter the forward path. No third-party account, n0 relay, or new API key is used. The run was `--offline`.

Real cellular (T36 owner procedure C), NAT/CGNAT (procedure A), a second device on the home LAN (procedure B) and battery (procedure D): unverified. No iPhone and no public relay host were available. QUIC hole punching was not implemented; see Requests.

4. Fixture hashes: none. The plaintext marker is a code constant, not a fixture file.

5. Files added or changed

- `crates/knobler-policy/src/lib.rs` — export `remote` (attempt 1)
- `crates/knobler-policy/src/main.rs` — `link-mac` and `link-phone` processes; private keys stay in memory (attempt 1)
- `crates/knobler-policy/src/remote/mod.rs` — module surface (attempt 1)
- `crates/knobler-policy/src/remote/error.rs` — link errors, pairing codes on the wire (attempt 1)
- `crates/knobler-policy/src/remote/record.rs` — journal read; `screen` checks revocation, expiry and off-LAN before the key compare
- `crates/knobler-policy/src/remote/e2e.rs` — X25519 + AES-256-GCM; hello parsed only from an already-read frame
- `crates/knobler-policy/src/remote/pipe.rs` — relay TLS 1.3; subject public key parsed from subjectPublicKeyInfo; planted-key tests
- `crates/knobler-policy/src/remote/relay.rs` — owner relay; a role is accepted only from the device that owns it
- `crates/knobler-policy/src/remote/session.rs` — direct-first dial; journal screen before the hello is parsed; approval, STOP, revoke, replay
- `crates/knobler-policy/src/remote/THIRD_PARTY.md` — no new crates; iroh not linked (attempt 1)
- `crates/knobler-policy/tests/remote.rs` — acceptance drills, plus expiry and wrong-role
- `evidence/T73/CHECKPOINT.md`, `evidence/T73/REPORT.md` — this trail

`Cargo.toml` and `Cargo.lock` were not changed.

6. Requests

- `evidence/T73/CHECKS.txt` is `CHECKS: FAIL` from `sh scripts/ci.sh --fast`. The only named failure is `portable_workload_runs_in_the_vm_with_egress_allowlist` in `knobler-sandbox`: the container hostagent forwarded UDP and then reported that it did not receive a `running` status. That path is outside T73. This session did not change it. Do not treat a container-runtime failure as a remote-link defect.
- MEMORY: iroh 1.6.0 cannot be linked until the owner accepts Unicode-3.0 (`icu_*`, `idna`) and CDLA-Permissive-2.0 (`webpki-roots`). T36 counted 331 packages in that tree. `scripts/license_check.py` rejects both licences.
- The T36 owner procedure (NAT/CGNAT, two devices, cellular, battery) was not run. It needs the owner's network, an iPhone, and T03. Do not treat the local relay tests as those measurements.
- QUIC address discovery and hole punching are unverified. They stay blocked on the licence decision above.
- `cargo fmt -p knobler-policy` returned `Operation not permitted` on `crates/knobler-policy/src/redact/mod.rs`, which is outside T73 paths. Formatting was limited to the remote files. An accidental format of `tests/redact_acceptance.rs` was restored.
- Earlier, cargo creating a target directory inside the worktree returned `Operation not permitted`. The passing run used `CARGO_TARGET_DIR=/tmp/t73-target` and did not write product files there.

7. Open risks and the next action

The relay authenticates peers by terminating TLS, then forwards inner ciphertext. A compromise of the relay host reveals who connected, not the approval or STOP text. There is no 0-RTT. Revocation closes the daemon session before the hello is parsed. The relay drops a key from its allow-list only when `revoke_peer` is called, so a stolen phone that still holds its key can complete TLS until that list is updated, and the Mac still rejects it from the journal. A pinned key can no longer be impersonated by planting its bytes outside subjectPublicKeyInfo, and it cannot take the other device's relay role.

Next action: an independent review reruns the cargo command. The owner runs procedure A–D from `evidence/T36/ADR.md` when a second device exists, and decides the iroh licences if QUIC hole punching is still required. The sandbox VM failure in `CHECKS.txt` belongs to the sandbox task, not to this link.
