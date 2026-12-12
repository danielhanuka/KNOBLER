# KNOBLER release and rollback runbook

All commands run from the repository root. Product runtime and CI use no paid API keys. Apple signing uses the owner's existing Xcode login only; no credential or provisioning profile is copied into the repository.

## 1. CI and shipped inventory

`bash scripts/ci.sh` builds and tests the Rust, web and Apple targets; validates the plan, supervisor, contracts and performance smoke; and runs the following release gates:

- `scripts/license_check.py` checks the allowlist and exact notice/SBOM equality. `--selftest` proves that seeded GPL Cargo and transitive vendored-npm dependencies fail. `--sbom` emits deterministic CycloneDX 1.6 JSON with the tag, full commit and SHA-256 for every component.
- `packaging/audit_assets.py` checks product names and requires every shipped image/media asset to have first-party provenance, reviewer, allowlisted license and a matching SHA-256 in `packaging/assets.json`. `--selftest` proves upstream branding, missing provenance and digest drift fail.
- `scripts/ci.sh --scan-only PATH...` uses `file`, `nm` and `otool` on Mach-O/static archives and rejects libintl/gettext load commands or symbols. Any future libghostty build must use `-Di18n=false`; the scan remains authoritative.
- `packaging/update.py selftest` proves v1 → v2 → rollback v1, unchanged user-data hashes and rejection of a tampered archive.

The SBOM covers the resolved Cargo graph, root npm graph, every SwiftPM pin, and only the runtime npm modules reachable from `web/surface/vendor/entry.js`. The two notice inventories are `docs/THIRD_PARTY_NOTICES.md` and `packaging/THIRD_PARTY_NOTICES.md`; neither alone is complete. Release output preserves both paths and all referenced license files.

Before a candidate is called verified, three more checks pass and are recorded with the candidate's evidence:

- **Clean clone.** A fresh clone of `main` at the tagged commit, `cargo build --release --locked -p knoblerd -p kn`, then `python3 tests/installed/gate.py --bin-dir PREFIX --ollama require` (private HOME, minimal PATH, temporary data root) ends `GATE PASSED`.
- **Public CI.** `python3 scripts/publish_public.py` scans clean, the snapshot is pushed, and the public `release-gates` run (image `xcode-27`) for that snapshot is green, including the step that installs, stops and uninstalls the service as `README.md` describes. A run that did not start counts as not run.
- **Screens.** The installed app is captured in light and dark appearance; new public images are viewed and listed in `docs/assets/REVIEWED_MEDIA.sha256`. See [`docs/DEFECT_PREVENTION.md`](../docs/DEFECT_PREVENTION.md) for why each check exists.

## 2. Tagged clean Apple builds

The driver refuses an untagged or dirty revision, checks XcodeGen 2.46.0, runs full CI, generates projects from the checked-in specs, scans the final signed app, writes `release/sbom.json`, notices, toolchain and `SHA256SUMS`, and records signing expiry in `release/signing.json`.

### Mac — current D-02/D-14 route

```bash
python3 packaging/apple_release.py mac \
  --tag phase2-rc1 \
  --output packaging/dist/phase2-rc1-mac
```

The default identity is `-` (ad-hoc) under D-14. It has no certificate expiry; `signing.json` records that fact explicitly. Ad-hoc signing is **not notarization** and does not promise a Gatekeeper-clean install. The owner must explicitly open the app on first launch.

To use an already available development identity instead, set `KNOBLER_MAC_SIGN_IDENTITY` and `KNOBLER_APPLE_TEAM_ID`. Do not put either value in the repository.

### Mac — notarized route only when the owner already has it

A future, owner-approved Developer ID route uses an existing `notarytool` keychain profile (created outside this task by `xcrun notarytool store-credentials`). The script never reads that profile's secret:

```bash
python3 packaging/apple_release.py mac \
  --tag TAG --output packaging/dist/TAG-mac \
  --identity 'Developer ID Application: …' \
  --notary-profile EXISTING_PROFILE \
  --require-notarization
```

It submits with `notarytool --wait`, staples and validates the ticket, assesses Gatekeeper, and only then creates the distribution ZIP. Ad-hoc or Apple Development identities are rejected for this mode. No paid membership is purchased or implied by T91.

### iPhone — current D-02 route

```bash
KNOBLER_APPLE_TEAM_ID=EXISTING_TEAM_ID \
python3 packaging/apple_release.py ios \
  --tag TAG --output packaging/dist/TAG-ios
```

This creates a development IPA using automatic Personal Team provisioning. `signing.json` records the embedded profile's actual `ExpirationDate` (not an assumed lifetime) and certificate fingerprint/expiry when available. iOS notarization is not applicable.

## 3. Owner clean-install launch checks (not simulated)

These physical-device checks are required before claiming REL-01:

1. Start from `release/release.json`; verify its tag and commit with `git rev-parse TAG^{commit}` and `git rev-parse HEAD`. Check `release/signing.json` for the signing route and expiry.
2. Mac: unzip into a clean `/Applications` (or a clean test volume), launch `Knobler.app`, start the local daemon/web UI and record the result with the signing evidence. Ad-hoc builds require the owner's explicit first-open action.
3. iPhone: connect and trust the owner's device, install the development IPA/app with Xcode Devices or `xcrun devicectl device install app --device DEVICE_ID APP_PATH`, then launch bundle `app.knobler.ios` (for example `xcrun devicectl device process launch --device DEVICE_ID app.knobler.ios`). Record OS/device class, result and provisioning expiry without recording device UDIDs in public evidence.
4. A clean install/launch that was not performed is `unverified`, never a pass inferred from `xcodebuild` or `codesign`.

## 4. Update and rollback

An update archive contains a content manifest and `payload/` (for a Mac update, the signed/notarized `Knobler.app` and any daemon binaries). `pack` requires an explicit compatibility assertion:

```bash
python3 packaging/update.py pack \
  --payload RELEASE_PAYLOAD --release TAG \
  --output packaging/dist/TAG.knobler-update \
  --data-compatible

python3 packaging/update.py apply \
  --package packaging/dist/TAG.knobler-update \
  --install-root INSTALL_ROOT --data-dir DATA_DIR

python3 packaging/update.py rollback \
  --install-root INSTALL_ROOT --data-dir DATA_DIR

python3 packaging/update.py status --install-root INSTALL_ROOT
```

`INSTALL_ROOT` and `DATA_DIR` must be disjoint. The updater creates content-addressed `releases/`, verifies every file's SHA-256 and mode, verifies bundled `.app` code signatures on macOS, then atomically switches `current`; `previous` supports one-step rollback. It never opens, migrates, replaces or deletes the data directory. Absolute/escaping paths and symlinks, duplicate entries, extra files and digest drift are rejected before activation.

`--data-compatible` means the new and old builds read and write the existing data format without migration. A schema-changing release must not use this updater until a separate owner-approved backup/migration/rollback design exists. The archive's internal hash manifest is integrity metadata, not a substitute for the signed release's `SHA256SUMS` and Apple code-signature verification.

## 5. Adding an asset

Add the file under a shipped Apple/web surface, then add its repository-relative path, `source: first-party`, creator, reviewer, allowlisted license and current `sha256:` to `packaging/assets.json`. Upstream logos/trademarks are not permitted as KNOBLER release branding. Run `python3 packaging/audit_assets.py`; a clean scan does not replace the named human provenance review for new artwork.
