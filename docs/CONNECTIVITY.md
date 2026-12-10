# KNOBLER 3.0 — Connectivity architecture

## Goals (from D-03, D-04, SEC-09, SEC-11)

- **No mandatory commercial cloud.** Owner controls the relay; no third-party account required for basic operation.
- **End-to-end encryption** with device-key authentication. Relay operator sees only ciphertext.
- **Direct path first** (QUIC with hole punching). Blind relay as fallback.
- **Biometric-bound approvals** on iPhone (Face ID / Touch ID over plan digest + revision + expiry).
- **Global emergency STOP** from every client, propagated to all workers, VMs and brokers.
- **Menu-bar helper** on Mac stays subscribed while main window is closed.

## Transport stack

```
┌─────────────────────────────────────────────────────────────────┐
│ Application (KCP over TLS 1.3 with device-key certs)            │
├─────────────────────────────────────────────────────────────────┤
│ QUIC (native, via iroh or quiche) — direct peer-to-peer first   │
│   └─ Fallback: owner-hosted blind relay (iroh relay node)       │
└─────────────────────────────────────────────────────────────────┘
```

## Device pairing (T28)

- Mutual device-key authentication over the approved local network.
- Keys generated in Secure Enclave (iPhone) and Keychain (Mac).
- TLS certs derived from device keys; no CA, no public PKI.
- Expiry and revocation enforced by the daemon.
- Replay protection: monotonic message sequence per pair.

## Off-LAN (T36, T73)

1. **Measure** NAT type and carrier-grade NAT on the owner's network.
2. **Primary**: iroh (MIT) for QUIC hole punching + encrypted streams. Verify license.
3. **Fallback**: WireGuard with router port mapping (boringtun or wireguard-go) or owner-hosted iroh relay.
4. **Optional overlay**: Headscale (MIT) for mesh if multiple remote nodes.
5. **Nothing listens on a public port** without the link's mutual authentication.

## Notifications (T37, T74, NTF-01)

- **Mac**: `UNUserNotificationCenter` from the menu-bar helper (login item inside app bundle). Actionable: Approve (Touch ID), Stop, Open.
- **iPhone**: APNs sent directly by daemon. Payloads end-to-end encrypted (AES-GCM with per-device keys). Decrypted by Notification Service Extension. Time-sensitive priority for approvals. Face ID-bound actions in the notification.
- **Missed notices** reconcile on next app open.
- **No third-party push service** (Firebase, OneSignal, etc.) — Apple Push Notification service only, with the owner's APNs key (needs paid Apple Developer Program per D-02).

## Threat drills (T73, T78)

- Stolen phone: revocation works; keys in Secure Enclave.
- Replayed message: sequence check and timestamp expiry reject it.
- Approval spoofing: biometric signature over plan digest, revision, expiry — cannot be forged without Face ID.
- Relay operator compromise: sees only ciphertext; cannot inject or decrypt.

## Owner decisions needed

| ID | Question | Default |
|---|---|---|
| D-02 | Apple Developer Program: free Personal Team (7-day provisioning, no APNs, ad-hoc/TestFlight only) or paid ($99/yr, APNs, notarization)? | Personal Team for T03, revisit at T22 |
| D-03 | Relay hosting: owner-hosted iroh relay on a VPS, or embedded relay in daemon (requires static IP / port forward)? | Owner-hosted on existing VPS if any |
| D-04 | APNs on iPhone with Personal Team? | No — blocked until paid membership |

## Integration with daemon

- `crates/knobler-policy/src/remote/` — pairing, TLS, QUIC, relay client.
- `crates/knoblerd/src/media/` — resumable attachment transfer (T75).
- `crates/knoblerd/src/notify/` — notification outbox, APNs sender, local notification bridge.
- `crates/knobler-policy/src/triage/` — approval triage rules (T67, SEC-08).
