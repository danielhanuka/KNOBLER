# knoblerd and kn dependencies

Pinned with `=` in `Cargo.toml`. Digest is the registry package SHA-256 from `Cargo.lock`; commit is from the package's Cargo VCS metadata (`.cargo_vcs_info.json`). Upstream release tags were not checked against the Git remotes in T11 (unverified). Every license below is on the allowed list; for dual or triple licenses KNOBLER uses the MIT or Apache-2.0 option. Notices ship as each package's `LICENSE*` files.

`kn` adds no runtime dependency beyond `knoblerd` and `knobler-proto`. Test-only: `tungstenite` (client side), `rusqlite 0.39.0` and `tempfile 3.23.0`, recorded in `crates/knobler-store/THIRD_PARTY.md`. Crates already used by other workspace members (`sha2`, `libc`, `bitflags`, `errno`, `cfg-if`, `digest` tree) are listed again only where knoblerd depends on them directly.

| Package | Direct | License | Commit | Registry SHA-256 |
| --- | --- | --- | --- | --- |
| `getrandom 0.3.4` | yes | MIT OR Apache-2.0 | `38e4ad38309a85b56eef4fc759535ccfc322ba9a` | `899def5c37c4fd7b2664648c28120ecec138e4d395b459e5ca34f9cce2dd77fd` |
| `rustix 1.1.6` | yes | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | `4a563ad698b2c20ff848515821023d2265a788d0` | `e5e76742e5294153d4dde1207dbec5bdd81eef6fabdc0d2118babadabfd858aa` |
| `httparse 1.10.1` | yes | MIT OR Apache-2.0 | `9f29e79f9832dbd0ae5220acb17c1866745bdecd` | `6dbf3de79e51f3d586ab4cb9d5c3e2c14aa28ed23d180cf89b4df0454a69cc87` |
| `time 0.3.44` | yes | MIT OR Apache-2.0 | `04c0ef283828e25a0c7fc270f28c053ceb26afcf` | `91e7d9e3bb61134e77bde20dd4825b97c010155709965fedf0f49bb138e52a9d` |
| `tungstenite 0.28.0` | yes | MIT OR Apache-2.0 | `2d4abe8dba23b283c1a3d2f4f4937c2f9a8d91e7` | `8628dcc84e5a09eb3d8423d6cb682965dea9133204e8fb3efee74c2a0c259442` |
| `sha2 0.10.9` | yes | MIT OR Apache-2.0 | `82c36a428f8d6f05f3bfccdedb243e9d1f85359d` | `a7507d819769d01a365ab707794a4084392c824f54a7a6a7862f8c3d0892b283` |
| `time-core 0.1.6` | no | MIT OR Apache-2.0 | `45b9932e57ffedb43257bf2837c171ebc37a73c3` | `40868e7c1d2f0b8d73e4a8c7f0ff63af4f6d19be117e90bd73eb1d62cf831c6b` |
| `deranged 0.5.9` | no | MIT OR Apache-2.0 | `aeb03a4be17fe287d5fdd509e9ae134d4b9999fc` | `9e9de72ce2ad1f90dc62fa25f0f430ef85eb4b0d8fa0be4f30373bc40a21d28e` |
| `powerfmt 0.2.1` | no | MIT OR Apache-2.0 | `3dd45162a7e64d6b354675e4282d0550dce8bfc8` | `4a6394b9e965e73d0a289ee54f589087e2c676aedf60885baf52c76b771e4958` |
| `num-conv 0.1.0` | no | MIT OR Apache-2.0 | `b6606e5c451f5fb2bffc085a6d8d9530f3d44a48` | `51d515d32fb182ee37cda2ccdcb92950d6a3c2893aa280e540671c2cd0f3b1d9` |
| `itoa 1.0.19` | no | MIT OR Apache-2.0 | `9339ca99a43c550b5ee36e2afe524d1c90413461` | `3bd1574e617a9a6c1f8f8181bd7e841e1f20e4277607ef28945765188d6284d4` |
| `http 1.6.0` | no | MIT OR Apache-2.0 | `91b02a18413b9fe27eab7c1978953abb6445be7d` | `a07dc2d082802d1782faa5b3c8ac252f3a4fc89f51e76c3f37dc2d1a5b857c05` |
| `bytes 1.12.2` | no | MIT | `67edc2b999d669eb4f471aff576e213dbcb58871` | `776dfebd015e2d8732c684a2c71003674ccb49457b539b9e82151ba38e96dd7c` |
| `data-encoding 2.11.1` | no | MIT | `834737d9c3dc957ce1b653959e3f35061dd77ade` | `4583a4551df46e2792f82ceeac45e850d2e2d5debba0b91f102385cda5b11f06` |
| `sha1 0.10.7` | no | MIT OR Apache-2.0 | `0b32162344ab2bbc3749889370927ae49137d4ae` | `a978451301f4db1d02937a4ab3ccce137717b81826e79b7d49ffe3244a13c3b8` |
| `rand 0.9.5` | no | MIT OR Apache-2.0 | `3474ec047279e5de32676c50154ff7d76d12a94e` | `b9ef1d0d795eb7d84685bca4f72f3649f064e6641543d3a8c415898726a57b41` |
| `rand_chacha 0.9.0` | no | MIT OR Apache-2.0 | `96f8df65ee6b4368d91a006f9c5b4a8050abae49` | `d3022b5f1df60f26e1ffddd6c66e8aa15de382ae63b3a0c1bfc0e4d3e3f325cb` |
| `rand_core 0.9.5` | no | MIT OR Apache-2.0 | `a34dab266970cd0986ecbefe6b5b7afa619234f4` | `76afc826de14238e6e8c374ddcc1fa19e374fd8dd986b0d2af0d02377261d83c` |
| `ppv-lite86 0.2.21` | no | MIT OR Apache-2.0 | `000a6cd6bbcb0b091381dc5f8fe6d6efa480b818` | `85eae3c4ed2f50dcfe72643da4befc30deadb458a9b590d720cde2f2b1e97da9` |
| `zerocopy 0.8.66` | no | BSD-2-Clause OR Apache-2.0 OR MIT | `6ad9091bae1e9e2d7007c3c77ee85a3386e688e2` | `cba8a86aee14fc8cc6c208af60854b3d4ab7185a9a369a12c648faa2716ff42a` |
| `thiserror 2.0.21` | no | MIT OR Apache-2.0 | `b1827ee06f81a7d7f954e676771e19a97f9f8e3b` | `09e52cb86a36cede5cb101bf8908837b3e4c6e5e59fe7fd85c23fb56200d189e` |
| `thiserror-impl 2.0.21` | no | MIT OR Apache-2.0 | `b1827ee06f81a7d7f954e676771e19a97f9f8e3b` | `fe5197923287db20a58125f0bc85c062f7f2c892de97b18c356f9efb14b28524` |
| `utf-8 0.7.6` | no | MIT OR Apache-2.0 | `9b4165786edaea2ef9cf48f75756537eacf7f20d` | `09cc8ee72d2a9becf2f2febe0205bbed8fc6615b7cb429ad062dc7b7ddd036a9` |
| `log 0.4.35` | no | MIT OR Apache-2.0 | `a46450ba763280c29d35b53aa8ad0ff1fc1d78d0` | `5d15f86d12da44cd8d4ec3c73984537eb7f4cadcb9776a575a0a8a05ca11005c` |
| `errno 0.3.15` | no | MIT OR Apache-2.0 | `4e3a9fc63211c0a958036dce5f9dbbeae54f8bc9` | `e35d6e78f4cebb90e51d543db8fe41528851d6deeef6ef21ebd4bfdc1e784776` |
| `bitflags 2.13.2` | no | MIT OR Apache-2.0 | `80ce9b545acb0bd42150695fc351889cac1d8eb4` | `3ded4057c258ba199e2d26386d3af3780957ecaee6c4ef4041c6b4b8b97c0b06` |
| `libc 0.2.191` | no | MIT OR Apache-2.0 | `ccc2ff4aaab962f7fde7b8edda7379c045b1ca12` | `65cd87c9a6d60536580b316ad985726104730a5151c99845f2490428ef91240a` |
