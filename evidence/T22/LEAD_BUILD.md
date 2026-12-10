# T22 — lead release build (outside the sandbox), 9 Dec 2026

Resolves the six blockers in `REVIEW.md` (attempt 1) on `main`, then builds from a tag. Every command below was run by the lead in `/Users/owner/Developer/KNOBLER` (main checkout, clean); outputs are verbatim or saved beside this file.

## Fixes on main — commit `bf516259b1f6b01dae60520d4493fc641e69bc1f`

| Blocker (REVIEW.md §5) | Resolution |
|---|---|
| 1. no release tag | annotated tag `phase2-rc1` → `bf516259b1f6b01dae60520d4493fc641e69bc1f` (`git rev-parse phase2-rc1^{commit}`) |
| 2. legacy `/` license syntax | `scripts/license_check.py` reads `A/B` as `A OR B` (D-14); selftest covers `MIT/Apache-2.0`, `Apache-2.0 / MIT`, rejects `MIT/`, `/MIT` |
| 3. `Unicode-3.0` | allowed by owner decision D-14 |
| 4. empty notices inventory | `docs/THIRD_PARTY_NOTICES.md`: 164 Cargo rows. Digest = `Cargo.lock` checksum; commit = `.cargo_vcs_info.json`; tag = upstream tag at that commit (`git ls-remote --tags`), else `untagged` (39 rows) — no tag name was guessed |
| 5. SBOM scope (SwiftPM, vendored CodeMirror) | **open, moved to T91** (its paths own `scripts/license_check.py`). Their notices ship in `artifacts/licenses/` (`SwiftTerm.md`, `codemirror-THIRD-PARTY-NOTICES.txt`); `h`, `swift-argument-parser`, `swift-png` from `apps/mac/Package.resolved` have no notice file yet |
| 6. Mac build and signing in the sandbox | built outside the sandbox; Xcode's package-plugin trust prompt for SwiftTerm's `SwiftTermBuildInfoPlugin` is skipped by `-skipPackagePluginValidation` (D-15) |

Also: `scripts/plan.py validate` no longer walks git-ignored `.build/` folders (it failed on SwiftTerm's own Markdown inside `apps/mac/.build/xcode/SourcePackages/`).

## Full CI at the tag

`KNOBLER_PROBE_SCRATCH=$PWD/.knobler-dev/tmp/ci-probe bash scripts/ci.sh` → `ci: PASS in 218s`, all 21 gates ok including `license allowlist`, `cargo test`, `xcodebuild mac`, `libintl scan (REL-06)`. Full log: `ci-full-phase2-rc1.txt`. `KNOBLER_PROBE_SCRATCH` is needed because `crates/knobler-sandbox/tests/forbidden.rs` requires its scratch under `$HOME`, and a plain shell's `TMPDIR` is under `/var/folders`.

## Release build from `phase2-rc1` (`git describe --exact-match` → `phase2-rc1`)

```bash
cargo build --release --workspace --locked
npm --prefix web run build
xcodebuild -quiet -project apps/mac/Knobler.xcodeproj -scheme Knobler -configuration Release \
  -destination "platform=macOS,arch=arm64" -derivedDataPath .knobler-dev/release/phase2-rc1/xcode \
  CODE_SIGN_IDENTITY=- CODE_SIGN_STYLE=Manual DEVELOPMENT_TEAM= -skipPackagePluginValidation build
codesign --verify --deep --strict Knobler.app   # → exit 0
```

Signing: ad-hoc (`Signature=adhoc`, `TeamIdentifier=not set`, `artifacts/codesign.txt`) under D-02/D-14 — no paid Apple identity, so there is no signing expiry; Gatekeeper will need the owner's explicit open on first launch (T23).

## Artifacts (`artifacts/`, digests in `artifacts/SHA256SUMS`)

- `Knobler-phase2-rc1-macos-arm64.zip` — `Knobler.app` (Release, arm64, ad-hoc), `ditto -c -k --keepParent`
- `knobler-phase2-rc1-bin-darwin-arm64.tar.gz` — `knoblerd`, `kn`, `knobler-policy`, `knobler-providers`, `knobler-learn`, `knobler-mcp-server`, `knobler-mcp-client`, `knobler-sandbox-probe`
- `knobler-phase2-rc1-web.tar.gz` — `web/surface/dist`
- `sbom.json` (`license_check.py --sbom`, 164 Cargo components), `license-check.txt` (`license check: ok`), `THIRD_PARTY_NOTICES.md`, `licenses/`
- `toolchain.txt` — Xcode 27.2 (27B52), Swift 6.4.2, cargo/rustc 1.100.1, node v24.23.0, XcodeGen 2.46.0, macOS 27.2.1

The `sbom.json` and `THIRD_PARTY_NOTICES.md` here are byte-identical to the tag: `git show phase2-rc1:docs/THIRD_PARTY_NOTICES.md | shasum -a 256` must equal the `THIRD_PARTY_NOTICES.md` line in `SHA256SUMS`.

## Left for T23 (owner)

Install `Knobler.app` in `/Applications`, first launch through Gatekeeper, start `knoblerd` and the web client, run the owner test card.
