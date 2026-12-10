# ADR T36: remote link between the Mac and the iPhone

Status: **provisional**, 2026-12-06. Confirmed or reversed by the owner procedure below, taken at T73. Requirement: NET-01. Owner decision: D-03.

## Decision

- **Default:** QUIC peer-to-peer with hole punching, embedded through `iroh =1.6.0`.
- **Fallback:** an owner-hosted blind relay (`iroh-relay =1.6.0`) over TLS, with an allow-list of paired endpoint ids. iroh switches between the two paths itself.
- **Contingency, if iroh is rejected (licence gate or T73 results):** WireGuard with a router port mapping (`wireguard-go` or `boringtun`). It does not work behind carrier-grade NAT without a public host.
- **Not chosen:** Headscale overlay. It adds a control server that needs a public host and a separate client on each device. Reconsider only if there are more than two remote nodes.

**Precondition for T73:** the owner must decide on two transitive licences (see "Licences"). Without that decision iroh cannot enter the product.

## Measured

Host: Mac15,6 (M3 Pro), macOS 27.2.1, rustc 1.100.1, release build (`environment.txt`). Both ends run on **one host in one process**. Request 1024 B, reply 256 B; 30 cold connects, 200 warm round trips. Times exclude Face ID, signing, radio and NAT. Raw output: `measure-loopback.txt`, `measure-lan-interface.txt`.

Median / p95 in ms, loopback (127.0.0.1):

| Path | cold bind+connect | cold connect+approval | warm approval round trip |
|---|---|---|---|
| iroh direct | 4.218 / 6.479 | 4.492 / 7.053 | 0.101 / 0.138 |
| iroh relay only | 6.652 / 6.944 | 7.243 / 7.747 | 0.215 / 0.377 |
| iroh relay, then direct | 6.304 / 6.713 | 6.906 / 7.375 | 0.103 / 0.131 |
| boringtun (handshake; datagram echo) | 0.254 / 0.298 | not comparable | 0.068 / 0.078 |

- "Relay, then direct": the direct path was selected at a median 8.982 ms (p95 9.703). With no NAT this shows the upgrade works; it does **not** show that hole punching succeeds.
- boringtun is not like for like: no TUN device, no TCP, no TLS. A real WireGuard design needs TCP and TLS inside the tunnel, which adds round trips.
- The same run bound to the Mac's `en0` address gave similar numbers (iroh direct cold connect 3.983 / 4.328). **This is not a LAN measurement:** the kernel routes it over `lo0`.

Real link, `measure-wifi-link.txt`: ICMP from the Mac to its Wi-Fi gateway, 100 packets, 0% loss, min/avg/max 2.774/4.292/16.470 ms (3.912 ms average with 1200 B). The gateway address is in the range iPhone Personal Hotspot uses, so this was probably a hotspot and **not the owner's home network** (not verified).

**Not measured:** QUIC between two devices on a LAN (no second host was available), any NAT traversal, CGNAT, cellular, the iPhone, battery, `wireguard-go`, router port mapping and Headscale.

## Security behaviour observed

| Check | Result |
|---|---|
| Relay forwards only ciphertext | Relay-to-client bytes (about 875 KB) did not contain the repeated plaintext marker. Positive control: the sender's public key was visible in the same capture. The capture was taken on the relay's plain-HTTP side. |
| Relay with an allow-list | An unpaired key was not admitted within 3 s. |
| iroh endpoint and an unpaired key | **The handshake is accepted.** The request was refused only by the application's id check. |

The relay operator still sees both endpoint ids, source IP addresses, timing and sizes.

## Comparison

Entries not backed by a measurement above are analysis.

| | iroh direct + relay | WireGuard + port mapping | Headscale overlay |
|---|---|---|---|
| Home behind CGNAT | direct may work; relay on a public host covers the rest | fails without a public host | needs a public control server |
| Listening on the home router | nothing to configure | one UDP port | nothing at home |
| Public host needed | for the relay | only as a workaround for CGNAT | yes |
| End to end, mutual keys | yes (Ed25519 ids) | yes (X25519, separate keys) | yes |
| Link to T28 pairing | the Ed25519 device key can serve as endpoint id (not tested) | second key pair to pair and revoke | third-party key lifecycle |
| iPhone | Rust library inside the app (iOS dependency tree resolves; not compiled for iOS) | a system-wide VPN needs the Network Extension entitlement; its availability on a Personal Team (D-02) is unverified | separate VPN client |
| Third-party account | none | none | none |

iroh wins because it is the only candidate that covers direct-first and blind relay in one library with no router setup and no system VPN.

## What T73 must do

1. Start from `presets::Minimal`. The `N0` preset publishes to and uses number 0's public DNS and relays, which D-03 does not allow as a requirement.
2. Build with `default-features = false`. The defaults add `portmapper` (asks the router to open ports) and `metrics`.
3. Check `remote_id` against the pairing registry, including revocation, expiry and the `device.off_lan` flag, **before** reading any data. Close open connections on revocation.
4. Configure relay access control. The relay default admits everyone.
5. Serve the relay over TLS. `CaTlsConfig::custom_roots` allows a pinned owner certificate without a public domain (read in source, not tested).
6. Enable the relay's QUIC address discovery. The spike disabled it, and without it hole punching has no external address to use.
7. Keep KCP's sequence and replay checks above the transport. Do not enable 0-RTT for approval or STOP.
8. iOS suspends background apps, so do not rely on a standing connection while the phone is locked. Notification is T74's APNs path; connect on open.

## Licences

Checked at the upstream tag or branch on 2026-12-06. Pins and registry digests are in `spike/Cargo.lock`.

| Component | Licence | Tag → commit | crates.io SHA-256 |
|---|---|---|---|
| iroh | MIT OR Apache-2.0 (some files derived from tailscale, BSD-3-Clause) | v1.6.0 → `9432590936f1bb9b7ad6d3933d5584c0da1478fd` | `b47ccc5094758ea037a2b87086a36f8f1964b64a0088b3e7e01533f290f7b6ad` |
| iroh-relay | MIT OR Apache-2.0 | same repository and tag | `4fe759bdaf2395995b4ae7411c8a6cd2e80cf52da9bb346cccc743228593d0f6` |
| boringtun | BSD-3-Clause | boringtun-0.7.1 → `253f7afb2b3df9e952065d10bf2af19913cb176b` | `15dd6a8a89cbe8997f37ca0cf035e6ea4d64cd2ecea4aed83ffb9f99f7126939` |
| wireguard-go | MIT | not pinned (not built) | none |
| Headscale | BSD-3-Clause (`docs/CONNECTIVITY.md` says MIT) | not pinned (not built) | none |

The spike's dependency tree for `aarch64-apple-darwin` has 331 packages. Outside the allow-list of AGENTS.md:

- `Unicode-3.0`: the `icu_*` family and its helpers (through `url` → `idna`), and `unicode-ident`. `unicode-ident` is already in the product lockfile.
- `CDLA-Permissive-2.0`: `webpki-roots` (through `iroh-relay`, `n0-dns-resolver`, `tokio-rustls-acme`). It is certificate data.

Neither is copyleft, but neither is on the list. `boringtun`'s README also says the project is being restructured and advises against its master branch.

## Relay hosting and cost

The relay needs a publicly reachable host. D-01 allows no new spending, so use an existing owner server if there is one. With no such server and a home behind CGNAT, the fallback cannot be deployed: that goes back to the owner.

## Owner procedure, taken at T73

Do not paste IP addresses, endpoint ids or account details into evidence. Record results in `evidence/T73/`.

**A. NAT and CGNAT** (can be done today; Mac on home Wi-Fi, all VPN and overlay apps off)

1. Open the router's status page and compare its WAN IPv4 address with your public IPv4 as seen from outside (from your own server, or a lookup you are willing to use). A WAN address in `100.64.0.0/10`, `10/8`, `172.16/12` or `192.168/16`, or one that differs, means CGNAT or double NAT. Record yes or no.
2. `python3 -I evidence/T36/spike/nat_check.py HOST1:PORT HOST2:PORT` with two STUN servers at different addresses that you choose. Each server learns your public IP. Record the printed lines.
3. Record whether the router gives the Mac a global IPv6 address and whether it can map a port.

**B. Two devices on the home LAN** (needs the T73 build)

4. 30 cold connects and 30 approvals from the iPhone. Record connect time, approval time (P20: at most 1.5 s including Face ID) and the selected path.

**C. Cellular** (iPhone Wi-Fi off)

5. 30 trials, spread over at least two places and two times of day: connect time, direct or relay, approval time (P21: at most 3 s), success or failure.
6. Send global STOP 10 times and record that every run stopped, with the delay.
7. Repeat 5 trials with direct paths disabled, so the relay alone is proven.
8. Capture on the relay host during step 7 and confirm that no request text appears.
9. Switch Wi-Fi to cellular during a session, and wake the Mac from sleep; record whether the link recovers.

**D. Battery** (iPhone unplugged, same brightness, cellular)

10. 60 minutes with the app closed, then 60 minutes with the app in the foreground and the link idle, then 60 minutes with one approval per minute. Record the battery percentage used for each (Settings → Battery, or Instruments).

**Pass and reversal rules** (the thresholds other than P20 and P21 are proposals for the owner to confirm)

- Keep the default if all approvals and STOPs succeed over cellular (direct or relay), p95 approval is within P21, and the idle link costs at most 2 percentage points per hour above the closed-app baseline.
- Direct success rate does not decide the choice; it sizes the relay. Below 50%, treat the relay as mandatory infrastructure.
- If iroh fails these on a network where the contingency can work, measure WireGuard with the same steps and revise this ADR.
