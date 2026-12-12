# Lead note — 10 Dec 2026

Request 2 is decided: **D-17**. Pairing moves to ECDSA P-256 (SHA-256) in `knobler-policy` under task T112, and this task now waits for it. No third-party TLS stack goes into the phone.

Next attempt:
- Use Security/Network.framework with a P-256 key: Secure Enclave on the device, a Keychain key in tests.
- Replace the Unix-socket stand-in in `RealDaemonTests` with the T109 TLS listener of a real `knoblerd` (`KNOBLERD_BIN`): pair, then do the same plan, status and a **non-empty** diff as a local client, a revision-bound approve, STOP, then `device.revoke` and a refused request.
- `swift test` and the device run are done by the lead outside the sandbox. Write exact commands in REPORT.md.
