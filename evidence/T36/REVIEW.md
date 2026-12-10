# Review T36 — Grok 4.7 (implementer: claude:sonnet, report says Claude Sonnet 5.5)

1. Rebuilt from the task branch at `b61ef68583b029a8f428c07646e49a89bc5694d9`:

```
CARGO_TARGET_DIR=${TMPDIR}t36-review-target cargo build --release --locked --offline --manifest-path evidence/T36/spike/Cargo.toml
```

Result: exit 0. `Finished release profile [optimized] target(s) in 1m 14s`. Toolchain on this machine: rustc 1.100.1, cargo 1.100.1. Supervisor `evidence/T36/CHECKS.txt` records `ci: PASS` for `sh scripts/ci.sh --fast`. I did not rerun `scripts/ci.sh`.

2. Each `Accept:` clause rerun by me.

Clause: `evidence/T36/ADR.md` picks a provisional default and fallback from analysis and LAN and loopback measurements, plus an owner procedure (NAT, cellular, battery) taken at T73.

The ADR picks provisional default `iroh` 1.6.0 QUIC peer-to-peer, fallback owner-hosted `iroh-relay` 1.6.0, contingency WireGuard with a router port mapping, and rejects Headscale for two nodes. Sections A, C and D of "Owner procedure, taken at T73" are NAT/CGNAT, cellular, and battery. The numbers in the ADR table match `measure-loopback.txt` and `measure-lan-interface.txt`. I reran the harness rather than trusting those files.

Loopback command and output:

```
${TMPDIR}t36-review-target/release/t36-link-spike 127.0.0.1
```

```
bind=loopback connects=30 round_trips=200 request=1024B reply=256B profile=release
iroh-direct: selected path = ip
iroh-direct: cold bind+connect               n=30   min=3.748 median=4.000 p95=4.313 max=33.275 ms
iroh-direct: cold bind+connect+approval      n=30   min=3.956 median=4.206 p95=4.553 max=33.590 ms
iroh-direct: warm approval round trip        n=200  min=0.056 median=0.081 p95=0.132 max=0.246 ms
iroh-direct: unpaired key handshake=accepted request_served=false
iroh-relay-only: selected path = relay
iroh-relay-only: cold bind+connect           n=30   min=5.240 median=6.368 p95=7.357 max=11.730 ms
iroh-relay-only: cold bind+connect+approval  n=30   min=5.960 median=6.954 p95=8.013 max=12.575 ms
iroh-relay-only: warm approval round trip    n=200  min=0.077 median=0.165 p95=0.360 max=0.492 ms
iroh-relay-only: relay->client bytes=874094 control(sender public key visible)=true plaintext_marker_visible=false
iroh-relay-only: unpaired key admitted by relay within 3 s=false
iroh-relay-then-direct: selected path = ip
iroh-relay-then-direct: cold bind+connect    n=30   min=5.051 median=6.321 p95=7.413 max=8.229 ms
iroh-relay-then-direct: cold bind+connect+approval n=30   min=5.427 median=6.821 p95=7.923 max=8.670 ms
iroh-relay-then-direct: warm approval round trip n=200  min=0.053 median=0.081 p95=0.120 max=2.925 ms
iroh-relay-then-direct: until direct path selected n=30   min=7.356 median=8.869 p95=10.822 max=10.901 ms
wireguard(boringtun): handshake              n=30   min=0.252 median=0.257 p95=0.339 max=0.839 ms
wireguard(boringtun): datagram round trip    n=200  min=0.026 median=0.050 p95=0.078 max=0.146 ms
exit=0
```

Same binary bound to the en0 address (the kernel routes that address via `lo0`; the ADR says so):

```
bind=lan-interface connects=30 round_trips=200 request=1024B reply=256B profile=release
iroh-direct: selected path = ip
iroh-direct: cold bind+connect               n=30   min=4.039 median=4.286 p95=4.439 max=31.480 ms
iroh-direct: cold bind+connect+approval      n=30   min=4.261 median=4.485 p95=4.659 max=31.800 ms
iroh-direct: warm approval round trip        n=200  min=0.057 median=0.088 p95=0.147 max=0.265 ms
iroh-direct: unpaired key handshake=accepted request_served=false
iroh-relay-only: selected path = relay
iroh-relay-only: cold bind+connect           n=30   min=5.556 median=6.632 p95=7.284 max=11.320 ms
iroh-relay-only: cold bind+connect+approval  n=30   min=5.881 median=7.079 p95=7.941 max=11.676 ms
iroh-relay-only: warm approval round trip    n=200  min=0.070 median=0.153 p95=0.345 max=0.459 ms
iroh-relay-only: relay->client bytes=868534 control(sender public key visible)=true plaintext_marker_visible=false
iroh-relay-only: unpaired key admitted by relay within 3 s=false
iroh-relay-then-direct: selected path = ip
iroh-relay-then-direct: cold bind+connect    n=30   min=5.153 median=6.391 p95=6.718 max=6.901 ms
iroh-relay-then-direct: cold bind+connect+approval n=30   min=5.576 median=6.890 p95=7.146 max=7.335 ms
iroh-relay-then-direct: warm approval round trip n=200  min=0.054 median=0.073 p95=0.119 max=2.645 ms
iroh-relay-then-direct: until direct path selected n=30   min=6.977 median=8.772 p95=9.815 max=9.865 ms
wireguard(boringtun): handshake              n=30   min=0.290 median=0.312 p95=0.722 max=0.830 ms
wireguard(boringtun): datagram round trip    n=200  min=0.037 median=0.045 p95=0.059 max=0.096 ms
exit=0
```

LAN command: `route -n get <en0 address>` and `ping -c 100 -i 0.2 <gateway>`. Addresses are omitted here.

```
route_to_own_en0 lo0
ping_exit 0
--- <gateway> ping statistics ---
100 packets transmitted, 100 packets received, 0.0% packet loss
round-trip min/avg/max/stddev = 2.685/3.488/6.581/0.430 ms
```

The implementer's `measure-wifi-link.txt` reports 2.774/4.292/16.470 ms on 100 packets. Same link, same loss, same few-millisecond band.

NAT procedure command:

```
python3 -I evidence/T36/spike/nat_check_selftest.py evidence/T36/spike/nat_check.py <en0 address>
```

```
delta=0 exit=0
result: endpoint-independent mapping (hole punching is plausible)
external port equals local port: False
mapped address is in 100.64.0.0/10: False
delta=1 exit=0
result: destination-dependent mapping (expect relay)
external port equals local port: False
mapped address is in 100.64.0.0/10: False
```

Analysis I checked against the cached crates, not against the report: `presets::Minimal` sets only the crypto provider (`iroh-1.6.0/src/endpoint/presets.rs`); `presets::N0` adds n0 DNS and the default relay map; iroh default features include `portmapper` and `metrics`; `iroh-relay` `RelayConfig` defaults `access` to `AllowAll`; `CaTlsConfig::custom_roots` exists. Crate SHA-256 values in the ADR match the files in the cargo cache. GitHub tag `v1.6.0` is commit `9432590936f1bb9b7ad6d3933d5584c0da1478fd`. Tag `boringtun-0.7.1` is commit `253f7afb2b3df9e952065d10bf2af19913cb176b`. Headscale `LICENSE` on `main` is BSD-3-Clause. `wireguard-go` `LICENSE` is MIT.

Result: pass.

3. Scope: `python3 scripts/plan.py scope T36`

```
15 files changed, 0 out of scope
```

4. Adversarial probe.

- Spike CLI: no argument, `not-an-ip`, and `256.1.1.1` each exit 1 (`usage: t36-link-spike <ip>` or `AddrParseError`).
- `nat_check.py` with two servers on the same IP exits 1 (`the two servers must have different IP addresses`). One argument exits 1. A fixture that reports `100.64.1.2` from both servers prints `mapped address is in 100.64.0.0/10: True`. A fixture that reports `10.1.2.3` prints `False`. Procedure step 1 still records RFC1918 WAN addresses by looking at the router, so the script's narrower check does not hide double NAT.
- During the loopback run, `lsof` showed only loopback TCP and UDP. During the en0-bound run it showed only private addresses, which on this host is the en0 address itself, and that address routes via `lo0`. No global address appeared. The harness did not open a path off the machine in these samples.
- Relay capture on both reruns was about 868–874 KB, the sender public key was visible, and the repeated plaintext marker was not. An unpaired key completed the iroh handshake and the application refused the request. The allow-list relay did not admit an unpaired key within 3 seconds.
- Active tree (`cargo tree --locked --offline --edges normal,build -f '{p}'`, 327 name-version pairs): every licence expression can be satisfied by MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, CC0-1.0 or Zlib, except `Unicode-3.0` (`icu_*`, `unicode-ident`) and `CDLA-Permissive-2.0` (`webpki-roots`). Those are the two the ADR sends to the owner. The ADR's "331 packages" is four higher than this count. The set outside the allow-list does not change.
- Report fixture hashes for the five spike files match `shasum -a 256` on the tree I reviewed.

5. Defects: none.

Open at requirement level (does not change this verdict): NET-01 approval and STOP over cellular, a real home NAT/CGNAT reading, phone battery, and QUIC between two devices. The ADR's owner procedure assigns those to T73. This sandbox has no second host and no iPhone.

VERDICT: PASS
