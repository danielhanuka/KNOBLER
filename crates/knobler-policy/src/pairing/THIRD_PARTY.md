# Pairing dependencies

Notices for crates added by device pairing. Digests are SHA-256 of the crates.io packages (`Cargo.lock` `checksum`). Commits are each package's `.cargo_vcs_info.json` `git.sha1`. Tags were read with `git ls-remote --tags` against the repository in that crate's `Cargo.toml`.

`sha2 0.10.9` was already noticed in `crates/knobler-store/THIRD_PARTY.md` and is unchanged. `ring` is not a dependency of this crate: `cargo tree -p knobler-policy -e normal -i ring` prints nothing. `Cargo.lock` still names `ring 0.17.14` (`a4689e6c2294d81e88dc6261c768b63bc4fcdb852be6d1352498b114f61383b7`) because `rustls-webpki` lists it as an optional dependency. The `ring` feature is not enabled.

| Package | Upstream release and commit | Registry package SHA-256 | Upstream notice files |
| --- | --- | --- | --- |
| `aws-lc-rs 1.19.0` | `v1.19.0` → `5d496f88b40f327e28315deecc1a5a1fd1e81e95` | `048006790404103c488e6c5616b3e7e702a71292aadda08e8f7698a9e0d2eb53` | `LICENSE` — ISC AND (Apache-2.0 OR ISC) |
| `aws-lc-sys 0.47.0` | `aws-lc-sys/v0.47.0` → `5d496f88b40f327e28315deecc1a5a1fd1e81e95` | `8bfbe32ac36b3c428696ce315464181bc4029d689fd58e3f2a4e58c252242f52` | `LICENSE`. Selected: ISC, Apache-2.0, MIT, BSD-3-Clause. The MIT-0 alternative is not selected. OpenSSL-derived code in that file is identified as Apache-2.0. |
| `rcgen 0.13.2` | `v0.13.2` → `447322c693d6ef6420ce61fdcdb6de516c04660a` | `75e669e5202259b5314d1ea5397316ad400819437857b90861765f24c4cf80a2` | `LICENSE` (MIT OR Apache-2.0) |
| `rustls 0.23.48` | tag `v/0.23.48` → `caa8b108a545eebbb9e7425a501660f464389a82` | `86c8de8f13bac4bb046743409c751e2343621c0293a805c143ede57c5c95c3f8` | `LICENSE-APACHE`, `LICENSE-ISC`, `LICENSE-MIT` |
| `rustls-pki-types 1.16.0` | tag `v/1.16.0` → `26de75cf1eab9143c5a97faa1effca237b401b86` | `102f35f7de7b06d8c61f1cff6592f5253e0dea431c74867aad5dfd70f44663fb` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `rustls-webpki 0.103.17` | tag `v/0.103.17` → `7d4f8d83cc13d3f4169ef774aebb6319a376e000` | `e3a0760a887c14823fca5a1c970b01d47c328c696c0c64829d1df50e8f853fd5` | `LICENSE` (ISC) |
| `time 0.3.44` | `v0.3.44` → `04c0ef283828e25a0c7fc270f28c053ceb26afcf` | `91e7d9e3bb61134e77bde20dd4825b97c010155709965fedf0f49bb138e52a9d` | `LICENSE-Apache`, `LICENSE-MIT` |
| `time-core 0.1.6` | time repo tag `v0.3.43` → `45b9932e57ffedb43257bf2837c171ebc37a73c3` (no `time-core` tag at this commit) | `40868e7c1d2f0b8d73e4a8c7f0ff63af4f6d19be117e90bd73eb1d62cf831c6b` | `LICENSE-Apache`, `LICENSE-MIT` |
| `zeroize 1.8.1` | `zeroize-v1.8.1` → `7050a8402b44344023cd8d27fe6e0e4055d6bdde` | `ced3678a2879b30306d323f4542626697a464a97c0a07c9aebf7ebca65cd4dde` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `yasna 0.5.2` | no matching git tag → `b7e65f9a4c317494cce2d18ea02b3d6eaaea7985` | `e17bb3549cc1321ae1296b9cdc2698e2b6cb1992adfa19a8c72e5b7a738f44cd` | no `LICENSE` file in the crate; `Cargo.toml` and `README.md` say MIT OR Apache-2.0 |
| `subtle 2.6.1` | `2.6.1` → `5457b5448b021d1da101ababbb854e6657233943` | `13c2bddecc57b384dee18652358fb23172facb8a2c51ccc10d74c157bdea3292` | `LICENSE` (BSD-3-Clause) |
| `once_cell 1.21.4` | `v1.21.4` → `80fe900b21f6d76c1a2ed74d3343e8a3a88c46d0` | `9f7c3e4beb33f85d45ae3e3a1792185706c8e16d043238c593331cc7cd313b50` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `untrusted 0.7.1` | no matching git tag → `c3a0e38470aa35565764a68c65b75b9e2ffd732d` | `a156c684c91ea7d62626509bce3cb4e1d9ed5c4d978f7b4352658f96a4c26b4a` | `LICENSE.txt` (ISC) |
| `untrusted 0.9.0` | no matching git tag → `89c8b8415f692d3803d183fc5fbf9ec08a6adcf4` | `8ecb6da28b8a351d773b68d5825ac39017e680750f980f3a1a85cd8dd28a47c1` | `LICENSE.txt` (ISC) |

Build scripts only, not linked into `knobler-policy`. Licenses were read from each crate's `Cargo.toml`. Registry checksums are those packages' `checksum` fields in `Cargo.lock`.

| Package | License selected |
| --- | --- |
| `cmake 0.1.58` | MIT OR Apache-2.0 |
| `cc 1.13.0` | MIT OR Apache-2.0 |
| `dunce 1.0.5` | CC0-1.0 OR Apache-2.0 (MIT-0 alternative not selected) |
| `fs_extra 1.3.0` | MIT |
| `jobserver 0.1.35` | MIT OR Apache-2.0 |
| `pkg-config 0.3.34` | MIT OR Apache-2.0 |
| `find-msvc-tools 0.1.17` | MIT OR Apache-2.0 |
| `shlex 2.0.1` | MIT OR Apache-2.0 |
