# Supplemental shipped third-party notices

This T91 supplement is read together with `docs/THIRD_PARTY_NOTICES.md`. Their combined **Shipped dependencies (SBOM)** tables must exactly equal the resolved Cargo, root npm, SwiftPM and vendored CodeMirror inventory emitted by `python3 scripts/license_check.py --sbom`. Each release must ship both inventories and every referenced license file.

## Shipped dependencies (SBOM)

| Ecosystem | Name | Version | License | Tag | Commit | Artifact digest |
|---|---|---|---|---|---|---|
| swiftpm | h | 1.0.1 | Apache-2.0 | 1.0.1 | aa3626829160917d4378330617971977cbd78f5b | sha256:96c0c6c16d24c260ea1fe0762dada301caab50d8e6498f177a47cea87445c21f |
| swiftpm | swift-argument-parser | 1.8.2 | Apache-2.0 | 1.8.2 | 6a52f3251125d74daf04fcbd5e6f08a75d074382 | sha256:7e164268443e3ab3423de69973113ce115ca2cc2a35d95f5849b752b301db291 |
| swiftpm | swift-png | 4.5.2 | Apache-2.0 | 4.5.2 | 2d17c6c51c098628574c0383f1119892655a73a2 | sha256:269208be88c5516c42cc369332e5bff07ccd21725d320444d29db199c21a7f2e |
| swiftpm | swiftterm | 1.99.5 | MIT | v1.99.5 | ec2cb009ad72ff56ef7046c5977278ea674f4f85 | sha256:b7fbc4abc00f44bdf97338eb6c8be77ff6af1079c983ecea847c71f95cf620f5 |
| npm | @codemirror/commands | 6.10.0 | MIT | 6.10.0 | 97194a642a26923fb8059efcb958d16f7da62905 | sha256:f1a61b74f63ed4b6cef881e36d783130087006c445d33634cbac65408f1cb5be |
| npm | @codemirror/language | 6.13.1 | MIT | 6.13.1 | 21a38068286652eceb17d8e02da88cbed52f8263 | sha256:e711ec28da046f6c163e777c5466d8ac805ee9ef5f51c511e8729c6789be7f83 |
| npm | @codemirror/state | 6.7.6 | MIT | 6.7.6 | 651084c8a322b3a19b2bb3e00eee7d4a61d641af | sha256:91d75acc955ceeaf86af9396c11cda7694fe6222aac8427fa033d89eff5ac839 |
| npm | @codemirror/streamparser | 6.0.0 | MIT | untagged | e8750deb555c08c6b9cea9956daf748c23e3da92 | sha256:b4888c5ab40350e7a1747d765948a8fa45cfd127c479dd4cdef8097046efe14a |
| npm | @codemirror/view | 6.38.6 | MIT | 6.38.6 | 05e9b6633b03f857178b1dd7f97739cea7cffd2e | sha256:1569dc5b617ae5f8081908c65b5d5fc05015d097fdab408f5e808e762d0f0241 |
| npm | @lezer/common | 1.5.7 | MIT | 1.5.7 | 885cff0d1b1623eb4c684ae2dda0e14624cb4543 | sha256:86538f2eddc95599553ee04b6d61eb757a144d35f97a981c945e71ba02befe2f |
| npm | @lezer/highlight | 1.2.5 | MIT | 1.2.5 | 411321ba47cffc8845e79e1a3c773e0bcaf8b5b5 | sha256:e349eec1ff4382439c1e6286ae937e0203a8349c5192e2e133863391775ac7ff |
| npm | @lezer/lr | 1.4.13 | MIT | 1.4.13 | df257eb65972a2eefef4c938108c6a0a5363eef5 | sha256:07b262963f115d8a95569ba1a05d35f54ea712709e3505312b99a19f9d27c3a4 |
| npm | @marijn/find-cluster-break | 1.0.4 | MIT | 1.0.4 | 098961685c964055851434a40cbffb815057cc06 | sha256:5d12b770b64d46632c84fcd18e1d4c09f195ed0f5dbc71f94a41f0af333eaeae |
| npm | crelt | 1.0.7 | MIT | 1.0.7 | 86f0f8a7ebc3a8655aa55c307e5f2d97c72c2d46 | sha256:3542299c0278fdc26aceb2b13d31bffbcb89d7367706bbc457130e3fd103c03e |
| npm | style-mod | 4.1.5 | MIT | 4.1.5 | 016e312a96913014ac794434ab777cbd2c5c0344 | sha256:c4a44844213a141da55c51a2f81d701acdb9944465328b4a2a6b9626c6d9fc39 |
| npm | w3c-keyname | 2.2.8 | MIT | 2.2.8 | 5ea93b04bb62230c7de4165e3a9b5c840f05cd44 | sha256:05d21484026d1f2dd842c843181e391e66d60f1d5dff292d562c3f40302dab36 |

## Pin provenance

- SwiftPM versions and commits come from `apps/mac/Package.resolved`. Tags were resolved with `git ls-remote --tags` on 9 December 2026. Each SHA-256 covers the output of `git archive --format=tar <full-commit>` at that exact commit. The SwiftTerm digest is identical to `apps/mac/licenses/SwiftTerm.md`.
- npm versions, tarball URLs and SHA-512 Subresource Integrity values come from `web/surface/vendor/package-lock.json`. Commits are the registry manifests’ `gitHead` values; tags were checked against the upstream repositories on 9 December 2026. `@codemirror/streamparser` is `untagged`: no upstream tag points at its published commit. Each SHA-256 below covers the exact registry tarball and was checked against the lockfile SHA-512.
- Only modules reachable from the three imports in `web/surface/vendor/entry.js` are shipped in `codemirror.js`. Monaco and esbuild share the build lockfile but are not in the shipped bundle and are therefore not rows in this inventory.

## Verbatim license files

The following paths contain the upstream license text extracted at the pinned source or verified registry artifact. They are copied into every release archive.

- `swiftpm h`: `packaging/licenses/swiftpm-h-LICENSE`
- `swiftpm swift-argument-parser`: `packaging/licenses/swiftpm-swift-argument-parser-LICENSE.txt`
- `swiftpm swift-png`: `packaging/licenses/swiftpm-swift-png-LICENSE`
- `swiftpm swiftterm`: `packaging/licenses/swiftpm-swiftterm-LICENSE`
- `npm @codemirror/commands`: `packaging/licenses/npm--codemirror-commands-LICENSE`
- `npm @codemirror/language`: `packaging/licenses/npm--codemirror-language-LICENSE`
- `npm @codemirror/state`: `packaging/licenses/npm--codemirror-state-LICENSE`
- `npm @codemirror/streamparser`: `packaging/licenses/npm--codemirror-streamparser-LICENSE`
- `npm @codemirror/view`: `packaging/licenses/npm--codemirror-view-LICENSE`
- `npm @lezer/common`: `packaging/licenses/npm--lezer-common-LICENSE`
- `npm @lezer/highlight`: `packaging/licenses/npm--lezer-highlight-LICENSE`
- `npm @lezer/lr`: `packaging/licenses/npm--lezer-lr-LICENSE`
- `npm @marijn/find-cluster-break`: `packaging/licenses/npm--marijn-find-cluster-break-LICENSE`
- `npm crelt`: `packaging/licenses/npm-crelt-LICENSE`
- `npm style-mod`: `packaging/licenses/npm-style-mod-LICENSE`
- `npm w3c-keyname`: `packaging/licenses/npm-w3c-keyname-LICENSE`
