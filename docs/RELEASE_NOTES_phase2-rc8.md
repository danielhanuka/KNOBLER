# Release notes: phase2-rc8

> **This is a release candidate, not a stable release.** It is pending the owner acceptance card (T23) and the final gate (G8). Do not treat it as production software.

Tag `phase2-rc8` → development-repository commit `dd645f01fe53240ebfea7a41928be8c3813a9671`. Signing route: ad-hoc (D-14). Built 12 Dec 2026 on macOS 27.2.1 with Xcode 27.2.

## What is in it

Compared with `phase2-rc5` (see [`CHANGELOG.md`](../CHANGELOG.md)):

- **T127** the central step of the owner card (a Hebrew goal, plan, approval, step, gates) completes with the local Ollama model on the installed build.
- **T128** the Mac window is usable after a relaunch with a long conversation history.
- **T129** `kn export create` and `kn export restore`: backup through the running service and offline restore into an empty root, verified before publication, with a private (0700/0600) restored root.
- Fixes: restore privacy, release-notice link and validation of release output, a PTY test race, supervisor sandbox builds for Swift and Rust sessions.

## How it was verified

The lead ran the automated part of the owner card on the installed build ([`evidence/T23/LEAD_RC8.md`](../evidence/T23/LEAD_RC8.md)). This is not the owner's run and not a sign-off.

| Check | Result (from the evidence) |
|---|---|
| `python3 packaging/apple_release.py mac --tag phase2-rc8` | `ci: PASS in 422s`, no step failed or skipped; every line of `SHA256SUMS` OK; `codesign --verify --deep --strict` OK |
| Installed-build gate (T116) with the local model | `GATE PASSED`; network stage: listeners and connections loopback or the configured LAN address only |
| Local-model replay of the card's central step (`--repeat 2`) | 6/6 PASS (5.8 to 7.6 s) |
| Connection sample during that replay | peers only `127.0.0.1:*`; outbound non-loopback connections: none |
| Relaunch with the owner's long history (T128), installed app | window and split view usable; resume, plan card, emergency stop and composer reachable |
| Backup and restore on the owner's data (T129) | rc7 export of 647 events; restore into an empty root is private; 645 project events byte-identical; doctor clean; tampered export and non-empty root refused |

`kn doctor` on the installed build reported all checks passing (journal hash chain intact, LAN listener on `en0`, `ollama` / `qwen2.5-coder:7b` selected).

## Known limitations

- **Not accepted by the owner.** Phone approval and STOP, reading the plan and diff in the clients, relaunch and Resume by hand, and the run with the network physically off are still to be done by the owner (T23).
- **Ad-hoc signed, not notarised.** Gatekeeper does not vouch for the app; the first open is explicit (right-click, Open).
- **One selectable adapter.** Only adapters that need no sign-in are offered; in this release that is the local Ollama model. Codex CLI has a manifest but its live suite is not verified on this machine. See [`adapters/ELIGIBILITY.md`](../adapters/ELIGIBILITY.md).
- **iPhone** pairs and passes tests against the real daemon; on-device passes and Hebrew voice (T71) wait for owner steps. Locked-phone notifications (T74) and Live Activities (T77) are deferred by D-19.
- **Measured misses.** The first benchmark run missed event delivery latency (P04) and journal write plus fsync (P05) and left many targets unverified ([`BENCHMARK_RESULTS.md`](BENCHMARK_RESULTS.md)).
- The user guide in Hebrew is a draft pending owner review (T94).
- A schema-changing update must not use the updater until a migration and rollback design exists ([`packaging/RELEASE.md`](../packaging/RELEASE.md)).

## Checksums

`packaging/dist/phase2-rc8-mac/release/SHA256SUMS` (release output; regenerate with the driver):

```
8decb9f9e29be0c670ad01b32d8e20f6cbfdd2826ba6e6dd9bb86d96addb58b4  Knobler-phase2-rc8-macos-arm64.zip
e27bafadfd1d0392a69515d6bf0d9a3a45f8bc8fa7289c2bb50677c61826cbfb  codesign.txt
8b2349b9320025a9fab28f12c8099b65fd8f2d941dcf0c2a7f2e3e79312b4783  release.json
2e44c2929f3c83691d683b0230752385f1909465480de66ceda08c2f779581e0  sbom.json
da0742f59350e257b5acbc2758d96717e88b637eff9040bb2042338cbeabc627  signing.json
2849a22c9907e5ea28a7576875da0b12b532eb798b8151efd80752e5f89eb712  toolchain.txt
```

The file also lists the notices, license texts and `dependency-pins.json` shipped with the release. Verify with `shasum -a 256 -c SHA256SUMS` from inside the `release/` directory.

## Install

Requirements: macOS on Apple silicon; Ollama with a local model.

1. Build (in the development repository, `git checkout phase2-rc8` first; the public repository has no tags): `cargo build --release --locked -p knoblerd -p kn`.
2. Copy `kn` and `knoblerd` from `target/release/` into one directory (a prefix such as `~/.local/opt/knobler/bin`).
3. Install the login service: `kn service install --port 47833 --lan en0:4733` (`--lan` is optional and lets a paired iPhone reach the daemon on the local network; without it the daemon listens on loopback only).
4. Check it: `kn doctor`.
5. Select the model: `kn adapter select --adapter ollama --model qwen2.5-coder:7b`.
6. Mac app: build the release with `python3 packaging/apple_release.py mac --tag phase2-rc8 --output packaging/dist/phase2-rc8-mac`, verify the checksums, unzip `Knobler-phase2-rc8-macos-arm64.zip` into `/Applications`, and open it explicitly the first time.

Back up with `kn export create --out DIR` before installing over existing data; restore steps are in [`RECOVERY.md`](RECOVERY.md). The data root (`~/.knobler`) is never touched by the app update.

## What is next

T23 (owner card), then T24, T94 and the G8 final gate. Only after G8 passes can a stable release be named.
