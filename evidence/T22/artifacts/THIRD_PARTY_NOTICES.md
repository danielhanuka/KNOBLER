# Third-party notices

The license allowlist is MIT, BSD-2-Clause, BSD-3-Clause, ISC, Apache-2.0, CC0-1.0, Zlib and Unicode-3.0 (D-14); legacy Cargo `A/B` license fields are read as `A OR B`. Run `python3 scripts/license_check.py --sbom` to emit the resolved Cargo and npm third-party inventory. Full CI checks package licenses and compares that inventory with the rows below. Add upstream notice text and pin each dependency to its tag, full commit and SHA-256 artifact digest.

## Shipped dependencies (SBOM)

| Ecosystem | Name | Version | License | Tag | Commit | Artifact digest |
|---|---|---|---|---|---|---|
| cargo | addr2line | 0.25.1 | Apache-2.0 OR MIT | 0.25.1 | f02db009deb9b441818afa49cb1b17453c1e4243 | sha256:1b5d307320b3181d6d7954e663bd7c774a838b8220fe0593c86d9fb09f498b4b |
| cargo | adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | untagged | 89a031a0f42eeff31c70dc598b398cbf31f1680f | sha256:320119579fcad9c21884f5c4861d16174d0e06250625266f50fe6898340abefa |
| cargo | aead | 0.5.2 | MIT OR Apache-2.0 | untagged | 1ae238c527c204dd9590e3abc406cfbb342d46ea | sha256:d122413f284cf2d62fb1b7db97e02edb8cda96d769b16e443a4f6195e35662b0 |
| cargo | aes | 0.8.4 | MIT OR Apache-2.0 | aes-v0.8.4 | f2dbee516b4d0cf4cb4f3045d09e35b5fd80087b | sha256:b169f7a6d4742236a0a00c541b845991d0ac43e546831af1249753ab4c3aa3a0 |
| cargo | aes-gcm | 0.10.3 | Apache-2.0 OR MIT | untagged | fa8197f11d79a079fcb1f6ef67fa9119ce6939b9 | sha256:831010a0f742e1209b3bcea8fab6a8e149051ba6099432c8cb2cc117dec3ead1 |
| cargo | atomic-waker | 1.1.2 | Apache-2.0 OR MIT | v1.1.2 | 9969a29ccd1fe298e2df7346849c0095ba303a64 | sha256:1505bd5d3d116872e7271a6d4e16d81d0c8570876c8de68093a09ac269d8aac0 |
| cargo | aws-lc-rs | 1.19.0 | ISC AND (Apache-2.0 OR ISC) | v1.19.0 | 5d496f88b40f327e28315deecc1a5a1fd1e81e95 | sha256:048006790404103c488e6c5616b3e7e702a71292aadda08e8f7698a9e0d2eb53 |
| cargo | aws-lc-sys | 0.47.0 | ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0) | aws-lc-sys/v0.47.0 | 5d496f88b40f327e28315deecc1a5a1fd1e81e95 | sha256:8bfbe32ac36b3c428696ce315464181bc4029d689fd58e3f2a4e58c252242f52 |
| cargo | backtrace | 0.3.76 | MIT OR Apache-2.0 | backtrace-v0.3.76 | 775f6a1ba62e7d35a1fac76e64c61d9d4687b5f2 | sha256:bb531853791a215d7c62a30daf0dde835f381ab5de4589cfe7c649d2cbe92bd6 |
| cargo | base16ct | 0.2.0 | Apache-2.0 OR MIT | untagged | 1987929403b544d4632121aacff3d28aa09a0771 | sha256:4c7f02d4ea65f2c1853089ffd8d2787bdbc63de2f0d29dedbcf8ccdfa0ccd4cf |
| cargo | base64ct | 1.8.3 | Apache-2.0 OR MIT | base64ct/v1.8.3 | 9adf88fe3e6e0fb9f8cf20b54747aff67a3eca6e | sha256:2af50177e190e07a26ab74f8b1efbfe2ef87da2116221318cb1c2e82baf7de06 |
| cargo | bitflags | 2.13.2 | MIT OR Apache-2.0 | 2.13.2 | 80ce9b545acb0bd42150695fc351889cac1d8eb4 | sha256:3ded4057c258ba199e2d26386d3af3780957ecaee6c4ef4041c6b4b8b97c0b06 |
| cargo | block-buffer | 0.10.4 | MIT OR Apache-2.0 | block-buffer-v0.10.4 | 6d35952d3d3b124bc1049ad6fb406b42b1ce4bfe | sha256:3078c7629b62d3f0439517fa394996acacc5cbc91c5a20d8c658e77abd503a71 |
| cargo | bumpalo | 3.20.4 | MIT OR Apache-2.0 | v3.20.4 | 9b301879f9c53ea2403d474187668fc1a46f3a1c | sha256:87a0cf66fd1eb2fb7b822cb78370d82303750809bc6ba855f3f58e517d3238db |
| cargo | bytes | 1.10.1 | MIT | v1.10.1 | 19d1427c971f6b619356966163459e43f797de2f | sha256:d71b6127be86fdcfddb610f7182ac57211d4b18a3e9c82eb2d17662f2227ad6a |
| cargo | cc | 1.13.0 | MIT OR Apache-2.0 | cc-v1.13.0 | 871d8ce840da5142487f846ad11bc0a0de8a624d | sha256:53b4e5299ae8fd0d9e848f3efafd5b4feed729b8c731df9d62375cb1efdc3f4e |
| cargo | cfg-if | 1.0.5 | MIT OR Apache-2.0 | v1.0.5 | 8b0a2b0fc1fa3b3741b9e72895f390cf499fe36f | sha256:4e7648175b45a9a48536d676f68d918270699102aa8dab5496df06904c914600 |
| cargo | cipher | 0.4.4 | MIT OR Apache-2.0 | cipher-v0.4.4 | 0af93f6076a76757c65cb2ef6f6abd9756440478 | sha256:773f3b9af64447d2ce9850330c473515014aa235e6a783b02db81ff39e4a3dad |
| cargo | cmake | 0.1.58 | MIT OR Apache-2.0 | v0.1.58 | 63190697197b34e5e5cd3cabf17da4fcab348bef | sha256:c0f78a02292a74a88ac736019ab962ece0bc380e3f977bf72e376c5d78ff0678 |
| cargo | const-oid | 0.9.6 | Apache-2.0 OR MIT | untagged | 4432bcc0b2b721865740517e609e166e01726ccc | sha256:c2459377285ad874054d797f3ccebf984978aa39129f6eafde5cdc8315b612f8 |
| cargo | cpufeatures | 0.2.17 | MIT OR Apache-2.0 | cpufeatures-v0.2.17 | 9d92d5e95ab4c07c5d8bfd024bf2a17e96d20feb | sha256:59ed5838eebb26a2bb2e58f6d5b5316989ae9d08bab10e0e6d103e656d1b0280 |
| cargo | crypto-bigint | 0.5.5 | Apache-2.0 OR MIT | untagged | 98f29002552211cbd37dd09d354d1514d84158c4 | sha256:0dc92fb57ca44df6db8059111ab3af99a63d5d0f8375d9972e319a379c6bab76 |
| cargo | crypto-common | 0.1.7 | MIT OR Apache-2.0 | crypto-common-v0.1.7 | 66a997ccf5776ce873da5a48e2885a9908e940f6 | sha256:78c8292055d1c1df0cce5d180393dc8cce0abec0a7102adb6c7b1eef6016d60a |
| cargo | ctr | 0.9.2 | MIT OR Apache-2.0 | ctr-v0.9.2 | 65320945adb1b6f7290e61b033f9e04ccdb2581b | sha256:0369ee1ad671834580515889b80f2ea915f23b8be8d0daa4bbaf2ac5c7590835 |
| cargo | data-encoding | 2.11.1 | MIT | v2.11.1 | 834737d9c3dc957ce1b653959e3f35061dd77ade | sha256:4583a4551df46e2792f82ceeac45e850d2e2d5debba0b91f102385cda5b11f06 |
| cargo | der | 0.7.10 | Apache-2.0 OR MIT | untagged | b7a60edfc7cb0d657e6b3d7b4f7fb0ceeed2e4e6 | sha256:e7c1832837b905bbfb5101e07cc24c8deddf52f93225eee6ead5f4d63d53ddcb |
| cargo | deranged | 0.5.9 | MIT OR Apache-2.0 | v0.5.9 | aeb03a4be17fe287d5fdd509e9ae134d4b9999fc | sha256:9e9de72ce2ad1f90dc62fa25f0f430ef85eb4b0d8fa0be4f30373bc40a21d28e |
| cargo | digest | 0.10.7 | MIT OR Apache-2.0 | digest-v0.10.7 | 344389411fd9718a0742435152e933a9e71461ee | sha256:9ed9a281f7bc9b7576e61468ba615a66a5c8cfdff42420a70aa82701a3b1e292 |
| cargo | dunce | 1.0.5 | CC0-1.0 OR MIT-0 OR Apache-2.0 | v1.0.5 | 1ee29a83526c9f4c3618e1335f0454c878a54dcf | sha256:92773504d58c093f6de2459af4af33faa518c13451eb8f2b5698ed3d36e7c813 |
| cargo | ecdsa | 0.16.9 | Apache-2.0 OR MIT | untagged | abd0175f3ae2dc4b118fa914e94c1fc4b0182ba9 | sha256:ee27f32b5c5292967d2d4a9d7f1e0b0aed2c15daded5a60300e4abb9d8020bca |
| cargo | elliptic-curve | 0.13.8 | Apache-2.0 OR MIT | untagged | 5ddf0f52f07f65f319ffd423c52e696406924d90 | sha256:b5e6043086bf7973472e0c7dff2142ea0b680d30e18d9cc40f267efbf222bd47 |
| cargo | equivalent | 1.0.3 | Apache-2.0 OR MIT | v1.0.3 | 4ee88130bd4ab3229e785533da2af641be22deac | sha256:00d174d5400e5e8fd687ad1049e2f578285fa914201b1af7e8b112a4546bd826 |
| cargo | errno | 0.3.15 | MIT OR Apache-2.0 | v0.3.15 | 4e3a9fc63211c0a958036dce5f9dbbeae54f8bc9 | sha256:e35d6e78f4cebb90e51d543db8fe41528851d6deeef6ef21ebd4bfdc1e784776 |
| cargo | fallible-iterator | 0.3.0 | MIT/Apache-2.0 | untagged | 11cfa0558045e52bdb473c9eab6a1eb35a54e302 | sha256:2acce4a10f12dc2fb14a218589d4f1f62ef011b2d0cc4b3cb1bba8e94da14649 |
| cargo | fallible-streaming-iterator | 0.1.9 | MIT/Apache-2.0 | v0.1.9 | 9217bc5e381b54b4ef4c38959488a5dc993b7b81 | sha256:7360491ce676a36bf9bb3c56c1aa791658183a54d2744120f27285738d90465a |
| cargo | fastrand | 2.5.0 | Apache-2.0 OR MIT | v2.5.0 | 7a1cc2c69ebde6cb3442809213db3fe19a2cb0ba | sha256:da7c62ceae207dd37ea5b845da6a0696c799f85e97da1ab5b7910be3c1c80223 |
| cargo | ff | 0.13.1 | MIT/Apache-2.0 | untagged | 851b0f61bbcf9a5b61027307144d8bd1f9b756ba | sha256:c0b50bfb653653f9ca9095b427bed08ab8d75a137839d9ad64eb11810d5b6393 |
| cargo | find-msvc-tools | 0.1.17 | MIT OR Apache-2.0 | find-msvc-tools-v0.1.17 | 871d8ce840da5142487f846ad11bc0a0de8a624d | sha256:f35b0b9b788e7109a8eb0607f5c8a13495edee3ef8e246f60f0664a7cd25b277 |
| cargo | fnv | 1.0.7 | Apache-2.0 / MIT | v1.0.7 | 4b4784ebfd3332dc61f0640764d6f1140e03a9ab | sha256:3f9eec918d3f24069decb9af1554cad7c880e2da24a9afd88aca000531ab82c1 |
| cargo | foldhash | 0.2.0 | Zlib | v0.2.0 | 8f878c636fda9c9e93384824ea45e06d03f009f5 | sha256:77ce24cb58228fbb8aa041425bb1050850ac19177686ea6e0f41a70416f56fdb |
| cargo | fs_extra | 1.3.0 | MIT | 1.3.0 | 1754296075e7cc4a25feaa876a3f4b9daccc0b98 | sha256:42703706b716c37f96a77aea830392ad231f44c9e9a67872fa5548707e11b11c |
| cargo | futures-core | 0.3.34 | MIT OR Apache-2.0 | 0.3.34 | 705e6b5c0f06535b1aac1cb1989a172b3d45be8c | sha256:92d699e522242e69e3003b94ecc1f960f3a5e015aa7c5d7486e65ad01dd94f5e |
| cargo | futures-sink | 0.3.34 | MIT OR Apache-2.0 | 0.3.34 | 705e6b5c0f06535b1aac1cb1989a172b3d45be8c | sha256:1944426bf7d03f1d14f708785e4b33efd750b36d48a157b836b3efc15ede8e1d |
| cargo | generic-array | 0.14.7 | MIT | untagged | 1397d2bb40c406901b7827161b73b34b056cbe3a | sha256:85649ca51fd72272d7821adaf274ad91c288277713d9c18820d8499a7ff69e9a |
| cargo | getrandom | 0.2.17 | MIT OR Apache-2.0 | v0.2.17 | b625985d852600a3eeb68556811e59e7c9a6a098 | sha256:ff2abc00be7fca6ebc474524697ae276ad847ad0a6b3faa4bcb027e9a4614ad0 |
| cargo | getrandom | 0.3.4 | MIT OR Apache-2.0 | v0.3.4 | 38e4ad38309a85b56eef4fc759535ccfc322ba9a | sha256:899def5c37c4fd7b2664648c28120ecec138e4d395b459e5ca34f9cce2dd77fd |
| cargo | getrandom | 0.4.3 | MIT OR Apache-2.0 | v0.4.3 | 5e7cd5733536844a9856dc7259bd4696bbe5e3ae | sha256:300e883d756b2e4ec94e02791f39b04b522276138852cfc41d9fb7e904106099 |
| cargo | ghash | 0.5.1 | Apache-2.0 OR MIT | ghash-v0.5.1 | 655c6cbef85b0faa7ff24c0686986cf2c27b2c6d | sha256:f0d8a4362ccb29cb0b265253fb0a2728f592895ee6854fd9bc13f2ffda266ff1 |
| cargo | gimli | 0.32.3 | MIT OR Apache-2.0 | 0.32.3 | 8bc8e622fcb9be20fc9f03c96bc6335d936b869d | sha256:e629b9b98ef3dd8afe6ca2bd0f89306cec16d43d907889945bc5d6687f2f13c7 |
| cargo | group | 0.13.0 | MIT/Apache-2.0 | untagged | 090a7ec2f2fca9b4ddec05e39123e57dc0d73a2f | sha256:f0f9ef7462f7c099f518d754361858f86d8a07af53ba9af0fe635bbccb151a63 |
| cargo | h2 | 0.4.12 | MIT | v0.4.12 | 41a0f805c833666a68a293641b0979362e411b5f | sha256:f3c0b69cfcb4e1b9f1bf2f53f95f766e4661169728ec61cd3fe5a0166f2d1386 |
| cargo | hashbrown | 0.16.1 | MIT OR Apache-2.0 | v0.16.1 | 1876e4f02708b93903d55ef598f68e82a826518f | sha256:841d1cc9bed7f9236f321df977030373f4a4163ae1a7dbfe1a51a2c1a51d9100 |
| cargo | hashbrown | 0.17.2 | MIT OR Apache-2.0 | v0.17.2 | 838464314d0fac9e797c9dc1da99e5a4c07c54ae | sha256:735eaa21a6a5ffb2e84362faaeb90c05ba8e19797ca30428478cb6ea3a4921bc |
| cargo | hashlink | 0.11.1 | MIT OR Apache-2.0 | v0.11.1 | fe151cc410a22009eb56157ce9ec101daad174ae | sha256:824e001ac4f3012dd16a264bec811403a67ca9deb6c102fc5049b32c4574b35f |
| cargo | hmac | 0.12.1 | MIT OR Apache-2.0 | hmac-v0.12.1 | 46797e3b44973a30edb9d7f3a3ebb41810061d90 | sha256:6c49c37c09c17a53d937dfbb742eb3a961d65a994e6bcdcf37e7399d0cc8ab5e |
| cargo | http | 1.3.1 | MIT OR Apache-2.0 | v1.3.1 | 8c1fb204b8594ce5cf198af8568453f9df4ed953 | sha256:f4a85d31aea989eead29a3aaf9e1115a180df8282431156e533de47660892565 |
| cargo | httparse | 1.10.1 | MIT OR Apache-2.0 | v1.10.1 | 9f29e79f9832dbd0ae5220acb17c1866745bdecd | sha256:6dbf3de79e51f3d586ab4cb9d5c3e2c14aa28ed23d180cf89b4df0454a69cc87 |
| cargo | indexmap | 2.14.2 | Apache-2.0 OR MIT | 2.14.2 | 41a870887c4c77adf665886e63df08f406bfe37a | sha256:cc4e190f5d26ca7051642629da2c52fc03bde85a03197c99408dcd291734c855 |
| cargo | inout | 0.1.4 | MIT OR Apache-2.0 | inout-v0.1.4 | 784ff3c76c907f80363ada7dc69c1d5831d4789f | sha256:879f10e63c20629ecabbb64a8010319738c66a5cd0c29b02d63d272b03751d01 |
| cargo | io-uring | 0.7.17 | MIT OR Apache-2.0 | v0.7.17 | 407099553d42019755e6d96a94e89448a93fb8ff | sha256:42a8b27af47f173c8ccb750868620435d2afc8190ca314356f9dc29470274123 |
| cargo | itoa | 1.0.19 | MIT OR Apache-2.0 | 1.0.19 | 9339ca99a43c550b5ee36e2afe524d1c90413461 | sha256:3bd1574e617a9a6c1f8f8181bd7e841e1f20e4277607ef28945765188d6284d4 |
| cargo | jobserver | 0.1.35 | MIT OR Apache-2.0 | 0.1.35 | 85ba04e3cf89e5c10e7b82de69f6be6dff9d3ec3 | sha256:1c00acbd29eabad4a2392fa0e921c874934dbbf4194312ad20f04a0ed67a3cb3 |
| cargo | js-sys | 0.3.107 | MIT OR Apache-2.0 | untagged | c93b8ae848d4d9e6beaeaf9516e18a7cadd818a2 | sha256:8dc09d2154098bbf4ef54eab6b117a3c24cbbffe94046b16ee6d6d4510584d3a |
| cargo | libc | 0.2.191 | MIT OR Apache-2.0 | 0.2.191 | ccc2ff4aaab962f7fde7b8edda7379c045b1ca12 | sha256:65cd87c9a6d60536580b316ad985726104730a5151c99845f2490428ef91240a |
| cargo | libsqlite3-sys | 0.37.0 | MIT | v0.39.0 | 2a1790a69107cd03dae85d501dcbdb11c5b32ef3 | sha256:b1f111c8c41e7c61a49cd34e44c7619462967221a6443b0ec299e0ac30cfb9b1 |
| cargo | linux-raw-sys | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | v0.12.1 | 0e2918cf3e366d9c923d4ca05f169b49d826db56 | sha256:32a66949e030da00e8c7d4434b251670a91556f4144941d37452769c25d58a53 |
| cargo | log | 0.4.35 | MIT OR Apache-2.0 | v0.4.35 | a46450ba763280c29d35b53aa8ad0ff1fc1d78d0 | sha256:5d15f86d12da44cd8d4ec3c73984537eb7f4cadcb9776a575a0a8a05ca11005c |
| cargo | memchr | 2.8.4 | Unlicense OR MIT | 2.8.4 | 9a179612d1a534ccd33546b9b21b44cc4ab3dfa6 | sha256:4566d79b1fa17cb1520b5ec00f8d8865b2121b8e2e27a6ebbac504f45d86eb36 |
| cargo | miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 | untagged | 44e43c7786e379b2b1a7fde4aa0e63be719e583d | sha256:1fa76a2c86f704bdb222d66965fb3d63269ce38518b83cb0575fca855ebb6316 |
| cargo | mio | 1.2.5 | MIT | v1.2.5 | 101e5b7c92b1b5f8abc0ba3eb81b264943e13e37 | sha256:20521a903f02b0a573cd6840e9d0a5a0cc043d361fe924092cd70f8556cc9c4a |
| cargo | num-conv | 0.1.0 | MIT OR Apache-2.0 | v0.1.0 | b6606e5c451f5fb2bffc085a6d8d9530f3d44a48 | sha256:51d515d32fb182ee37cda2ccdcb92950d6a3c2893aa280e540671c2cd0f3b1d9 |
| cargo | object | 0.37.3 | Apache-2.0 OR MIT | 0.37.3 | 916c47b90e5c0bea139ca4bdfc53811f7d2c3383 | sha256:ff76201f031d8863c38aa7f905eca4f53abbfa15f609db4277d44cd8938f33fe |
| cargo | once_cell | 1.21.4 | MIT OR Apache-2.0 | v1.21.4 | 80fe900b21f6d76c1a2ed74d3343e8a3a88c46d0 | sha256:9f7c3e4beb33f85d45ae3e3a1792185706c8e16d043238c593331cc7cd313b50 |
| cargo | opaque-debug | 0.3.1 | MIT OR Apache-2.0 | opaque-debug-v0.3.1 | dd4adddf8b716bb51eb8ccb8c73e47bff1e358aa | sha256:c08d65885ee38876c4f86fa503fb49d7b507c2b62552df7c70b2fce627e06381 |
| cargo | p256 | 0.13.2 | Apache-2.0 OR MIT | untagged | d21a81b2be325db940502fdc5299094b79b450f0 | sha256:c9863ad85fa8f4460f9c48cb909d38a0d689dba1f6f6988a5e3e0d31071bcd4b |
| cargo | pem-rfc7468 | 0.7.0 | Apache-2.0 OR MIT | untagged | 66e782b01d58aeea7dd57213c2e262211e98a9c0 | sha256:88b39c9bfcfc231068454382784bb460aae594343fb030d46e9f50a645418412 |
| cargo | pin-project-lite | 0.2.19 | Apache-2.0 OR MIT | v0.2.19 | 84b4841c36fc562b54b8c4be8f31d741cf20dc83 | sha256:f120c8d5021b34abd2f2ffd7ee96687cbcd6c54a3e68d86b6169f4a5cd480ffe |
| cargo | pkcs8 | 0.10.2 | Apache-2.0 OR MIT | untagged | 7736dd21389b8820dfeb396e8c4c932de93d3ddf | sha256:f950b2377845cebe5cf8b5165cb3cc1a5e0fa5cfa3e1f7f55707d8fd82e0a7b7 |
| cargo | pkg-config | 0.3.34 | MIT OR Apache-2.0 | 0.3.34 | a8852cc148f8f7d504bf3a62444c298dcd3637f0 | sha256:f6b464fbc74e149a392436b17d523f769e057cb6877f6a5c4618bc6f11800548 |
| cargo | polyval | 0.6.2 | Apache-2.0 OR MIT | polyval-v0.6.2 | 4e7d04f7c8e44f634ada8c673c8cb1672a64d374 | sha256:9d1fe60d06143b2430aa532c94cfe9e29783047f06c0d7fd359a9a51b729fa25 |
| cargo | powerfmt | 0.2.1 | MIT OR Apache-2.0 | v0.2.1 | 3dd45162a7e64d6b354675e4282d0550dce8bfc8 | sha256:4a6394b9e965e73d0a289ee54f589087e2c676aedf60885baf52c76b771e4958 |
| cargo | ppv-lite86 | 0.2.21 | MIT OR Apache-2.0 | ppv-lite86-0.2.21 | 000a6cd6bbcb0b091381dc5f8fe6d6efa480b818 | sha256:85eae3c4ed2f50dcfe72643da4befc30deadb458a9b590d720cde2f2b1e97da9 |
| cargo | primeorder | 0.13.6 | Apache-2.0 OR MIT | untagged | bfd7b49d080270e4b260a6707a603c6ce8c66116 | sha256:353e1ca18966c16d9deb1c69278edbc5f194139612772bd9537af60ac231e1e6 |
| cargo | proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | 1.0.107 | ed8a5497669cd63db33bf24646f261b012bbbc4a | sha256:985e7ec9bb745e6ce6535b544d84d6cd6f7ad8bd711c398938ae983b91a766d9 |
| cargo | quote | 1.0.47 | MIT OR Apache-2.0 | 1.0.47 | 723dcb47d3f0ddc896e17287c8a8d3f2ea2317d5 | sha256:1fbf4db142a473a8d80c26bbf18454ed458bf8d26c8219c331daecfdbd079001 |
| cargo | r-efi | 5.3.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | v5.3.0 | 97b55bed1c2c91dcbf787674849f05337ff80b33 | sha256:69cdb34c158ceb288df11e18b4bd39de994f6657d83847bdffdbd7f346754b0f |
| cargo | r-efi | 6.0.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | v6.0.0 | 7e1b0322d31d625f81a5656096330934f9cd835d | sha256:f8dcc9c7d52a811697d2151c701e0d08956f92b0e24136cf4cf27b57a6a0d9bf |
| cargo | rand | 0.9.5 | MIT OR Apache-2.0 | 0.9.5 | 3474ec047279e5de32676c50154ff7d76d12a94e | sha256:b9ef1d0d795eb7d84685bca4f72f3649f064e6641543d3a8c415898726a57b41 |
| cargo | rand_chacha | 0.9.0 | MIT OR Apache-2.0 | 0.9.0 | 96f8df65ee6b4368d91a006f9c5b4a8050abae49 | sha256:d3022b5f1df60f26e1ffddd6c66e8aa15de382ae63b3a0c1bfc0e4d3e3f325cb |
| cargo | rand_core | 0.6.4 | MIT OR Apache-2.0 | rand_core-0.6.4 | 89a1336b934c68ddce548127c6f8afd910b35a18 | sha256:ec0be4795e2f6a28069bec0b5ff3e2ac9bafc99e6a9a7dc3547996c5c816922c |
| cargo | rand_core | 0.9.5 | MIT OR Apache-2.0 | untagged | a34dab266970cd0986ecbefe6b5b7afa619234f4 | sha256:76afc826de14238e6e8c374ddcc1fa19e374fd8dd986b0d2af0d02377261d83c |
| cargo | rcgen | 0.13.2 | MIT OR Apache-2.0 | v0.13.2 | 447322c693d6ef6420ce61fdcdb6de516c04660a | sha256:75e669e5202259b5314d1ea5397316ad400819437857b90861765f24c4cf80a2 |
| cargo | rfc6979 | 0.4.0 | Apache-2.0 OR MIT | untagged | 7093bbad82628a44e255c61c5a8389449869bc81 | sha256:f8dd2a808d456c4a54e300a23e9f5a67e122c3024119acbfd73e3bf664491cb2 |
| cargo | ring | 0.17.14 | Apache-2.0 AND ISC | untagged | 2723abbca9e83347d82b056d5b239c6604f786df | sha256:a4689e6c2294d81e88dc6261c768b63bc4fcdb852be6d1352498b114f61383b7 |
| cargo | rsqlite-vfs | 0.1.1 | MIT | untagged | 1bb309784f25c401ddf95131dcde4c4cdad7aee7 | sha256:c51c9ae4df8a7fba42103df5c621fa3c37eccf3a3c650879e90fc48b11cc192c |
| cargo | rusqlite | 0.39.0 | MIT | v0.39.0 | 2a1790a69107cd03dae85d501dcbdb11c5b32ef3 | sha256:a0d2b0146dd9661bf67bb107c0bb2a55064d556eeb3fc314151b957f313bcd4e |
| cargo | rustc-demangle | 0.1.28 | MIT/Apache-2.0 | rustc-demangle-v0.1.28 | 1fd8a3e2a25e6cb5a75cf7806dc0c421cfd94465 | sha256:b74b56ffa8bb2830709a538c2cbcae9aa062db0d2a42563bfb09bdaae44020eb |
| cargo | rustix | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | v1.1.6 | 4a563ad698b2c20ff848515821023d2265a788d0 | sha256:e5e76742e5294153d4dde1207dbec5bdd81eef6fabdc0d2118babadabfd858aa |
| cargo | rustls | 0.23.48 | Apache-2.0 OR ISC OR MIT | v/0.23.48 | caa8b108a545eebbb9e7425a501660f464389a82 | sha256:86c8de8f13bac4bb046743409c751e2343621c0293a805c143ede57c5c95c3f8 |
| cargo | rustls-pki-types | 1.16.0 | MIT OR Apache-2.0 | v/1.16.0 | 26de75cf1eab9143c5a97faa1effca237b401b86 | sha256:102f35f7de7b06d8c61f1cff6592f5253e0dea431c74867aad5dfd70f44663fb |
| cargo | rustls-webpki | 0.103.17 | ISC | v/0.103.17 | 7d4f8d83cc13d3f4169ef774aebb6319a376e000 | sha256:e3a0760a887c14823fca5a1c970b01d47c328c696c0c64829d1df50e8f853fd5 |
| cargo | rustversion | 1.0.23 | MIT OR Apache-2.0 | 1.0.23 | 3a7c76605450b9a7299c6502a421909de9126a59 | sha256:cf54715a573b99ac80df0bc206da022bcd442c974952c7b9720069370852e21f |
| cargo | sec1 | 0.7.3 | Apache-2.0 OR MIT | untagged | c07eecfb9565ae5268ae484f9d6f5e913959c301 | sha256:d3e97a565f76233a6003f9f5c54be1d9c5bdfa3eccfb189469f11ec4901c47dc |
| cargo | serde | 1.0.229 | MIT OR Apache-2.0 | v1.0.229 | 7fc3b4c30c94f73a96ebd1553f2b090d928fc3a8 | sha256:4148590afebada386688f18773da617792bf2ef03ffc1e4cbd2b1d45b023e0ba |
| cargo | serde_core | 1.0.229 | MIT OR Apache-2.0 | v1.0.229 | 7fc3b4c30c94f73a96ebd1553f2b090d928fc3a8 | sha256:67dca2c9c51e58a4791a4b1ed58308b39c64224d349a935ab5039aa360942a48 |
| cargo | serde_derive | 1.0.229 | MIT OR Apache-2.0 | v1.0.229 | 7fc3b4c30c94f73a96ebd1553f2b090d928fc3a8 | sha256:e7a5d71263a5a7d47b41f6b3f06ba276f10cc18b0931f1799f710578e2309348 |
| cargo | sha1 | 0.10.7 | MIT OR Apache-2.0 | sha1-v0.10.7 | 0b32162344ab2bbc3749889370927ae49137d4ae | sha256:a978451301f4db1d02937a4ab3ccce137717b81826e79b7d49ffe3244a13c3b8 |
| cargo | sha2 | 0.10.9 | MIT OR Apache-2.0 | sha2-v0.10.9 | 82c36a428f8d6f05f3bfccdedb243e9d1f85359d | sha256:a7507d819769d01a365ab707794a4084392c824f54a7a6a7862f8c3d0892b283 |
| cargo | shlex | 2.0.1 | MIT OR Apache-2.0 | untagged | e82b1411beb7c92871c2c078c9ab415bbcf207ef | sha256:f8fadd59c855ef2080decdef8ff161eb6661b86933c9d82e5ba29dc602a55aba |
| cargo | signature | 2.2.0 | Apache-2.0 OR MIT | untagged | 5adcd4819b380b4aaec2b57c6bf3f2239a109060 | sha256:77549399552de45a898a580c1b41d445bf730df867cc44e6c0233bbc4b8329de |
| cargo | slab | 0.4.12 | MIT | v0.4.12 | a1e4346070a48c936d808de75191dee5d01e433c | sha256:0c790de23124f9ab44544d7ac05d60440adc586479ce501c1d6d7da3cd8c9cf5 |
| cargo | smallvec | 1.16.6 | MIT OR Apache-2.0 | v1.16.6 | 347b5c346168f9648bf4298d6ed49deda7e18aeb | sha256:3244542535d5de959d90ec55d1b5ff0fd2bb7b1310223907d5f11932847f7b59 |
| cargo | socket2 | 0.6.5 | MIT OR Apache-2.0 | v0.6.5 | 239dd83a4ced08e514d2c38942aab99791119f0d | sha256:c3d1e2c7f27f8d4cb10542a02c49005dbd6e93095799d6f3be745fae9f8fedd4 |
| cargo | spki | 0.7.3 | Apache-2.0 OR MIT | untagged | 15ea461dc3484d48710deed932e4d3d9052c1f9b | sha256:d91ed6c858b01f942cd56b37a94b3e0a1798290327d1236e4d9cf4eaca44d29d |
| cargo | sqlite-wasm-rs | 0.5.5 | MIT | 0.5.5 | f2bb5109c07bf3d7ab800704c0f2373e6c7aa3b4 | sha256:dc3efc0da82635d7e1ced0053bbbfa8c7ab9645d0bf36ceb4f7127bb85315d75 |
| cargo | subtle | 2.6.1 | BSD-3-Clause | 2.6.1 | 5457b5448b021d1da101ababbb854e6657233943 | sha256:13c2bddecc57b384dee18652358fb23172facb8a2c51ccc10d74c157bdea3292 |
| cargo | syn | 2.0.119 | MIT OR Apache-2.0 | 2.0.119 | 3295f9e9841785ac88a5e558c884854d5fb7d67f | sha256:872831b642d1a07999a962a351ed35b955ea2cfc8f3862091e2a240a84f17297 |
| cargo | syn | 3.0.10 | MIT OR Apache-2.0 | 3.0.10 | 97ec37dda8a893a460066da694fd1eb7cb30538a | sha256:4ae9ccbea3a7b0b09443036490c8f34a8b1b760fd345e5c0dae0aac718faea79 |
| cargo | tempfile | 3.23.0 | MIT OR Apache-2.0 | v3.23.0 | fe9f4a305b785abd1f4f912c8304bcc90024f695 | sha256:2d31c77bdf42a745371d260a26ca7163f1e0924b64afa0b688e61b5a9fa02f16 |
| cargo | thiserror | 2.0.21 | MIT OR Apache-2.0 | 2.0.21 | b1827ee06f81a7d7f954e676771e19a97f9f8e3b | sha256:09e52cb86a36cede5cb101bf8908837b3e4c6e5e59fe7fd85c23fb56200d189e |
| cargo | thiserror-impl | 2.0.21 | MIT OR Apache-2.0 | 2.0.21 | b1827ee06f81a7d7f954e676771e19a97f9f8e3b | sha256:fe5197923287db20a58125f0bc85c062f7f2c892de97b18c356f9efb14b28524 |
| cargo | time | 0.3.44 | MIT OR Apache-2.0 | v0.3.44 | 04c0ef283828e25a0c7fc270f28c053ceb26afcf | sha256:91e7d9e3bb61134e77bde20dd4825b97c010155709965fedf0f49bb138e52a9d |
| cargo | time-core | 0.1.6 | MIT OR Apache-2.0 | v0.3.43 | 45b9932e57ffedb43257bf2837c171ebc37a73c3 | sha256:40868e7c1d2f0b8d73e4a8c7f0ff63af4f6d19be117e90bd73eb1d62cf831c6b |
| cargo | time-macros | 0.2.24 | MIT OR Apache-2.0 | v0.3.43 | 45b9932e57ffedb43257bf2837c171ebc37a73c3 | sha256:30cfb0125f12d9c277f35663a0a33f8c30190f4e4574868a330595412d34ebf3 |
| cargo | tinyvec | 1.13.3 | Zlib OR Apache-2.0 OR MIT | v1.13.3 | e343bbbb5a6594c9d57de718e6f232e6c0115dcb | sha256:fd3ca314f692efd6c868f8408f53fe444634a845f96c028b97d35f6a1f79f0ee |
| cargo | tokio | 1.47.1 | MIT | tokio-1.47.1 | be8ee45b3fc2d107174e586141b1cb12c93e2ddf | sha256:89e49afdadebb872d3145a5638b59eb0691ea23e46ca484037cfab3b76b95038 |
| cargo | tokio-macros | 2.5.0 | MIT | tokio-macros-2.5.0 | cc974a646bd3932c148e300a92fda387c23768dd | sha256:6e06d43f1345a3bcd39f6a56dbb7dcab2ba47e68e8ac134855e7e2bdbaf8cab8 |
| cargo | tokio-util | 0.7.19 | MIT | tokio-util-0.7.19 | f2189d3bd69d22638158a0ca8163b2e8daf18c5f | sha256:494815d09bf52b5548659851081238f0ca39ff638363907596da739561c62c52 |
| cargo | tracing | 0.1.44 | MIT | tracing-0.1.44 | 2d55f6faf9be83e7e4634129fb96813241aac2b8 | sha256:63e71662fa4b2a2c3a26f570f037eb95bb1f85397f3cd8076caed2f026a6d100 |
| cargo | tracing-core | 0.1.36 | MIT | tracing-core-0.1.36 | 10a9e838a35e6ded79d66af246be2ee05417136d | sha256:db97caf9d906fbde555dd62fa95ddba9eecfd14cb388e4f491a66d74cd5fb79a |
| cargo | tungstenite | 0.28.0 | MIT OR Apache-2.0 | v0.28.0 | 2d4abe8dba23b283c1a3d2f4f4937c2f9a8d91e7 | sha256:8628dcc84e5a09eb3d8423d6cb682965dea9133204e8fb3efee74c2a0c259442 |
| cargo | typenum | 1.20.1 | MIT OR Apache-2.0 | v1.20.1 | 0db9a0f731981f29266b63586c29fa07e4477b1a | sha256:b6f5e870be6c3b371b77fe0ee0bafb859fa4964b4404c27de1d380043c4dda20 |
| cargo | unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | 1.0.27 | c1ac3afb721f3cea6527bc2255340a04d0de3ca0 | sha256:a2c754d6c33795a1c324727428e5a7dedb5b06195f9890bdbcba760d3e246563 |
| cargo | unicode-normalization | 0.1.25 | MIT OR Apache-2.0 | untagged | 5a69b3bafb625caccdec7871a42bed0d9a6604d1 | sha256:5fd4f6878c9cb28d874b009da9e8d183b5abc80117c40bbd187a1fde336be6e8 |
| cargo | universal-hash | 0.5.1 | MIT OR Apache-2.0 | untagged | 742af86f821d7f79e76962d302c819b14622a485 | sha256:fc1de2c688dc15305988b563c3854064043356019f97a4b46276fe734c4f07ea |
| cargo | untrusted | 0.7.1 | ISC | untagged | c3a0e38470aa35565764a68c65b75b9e2ffd732d | sha256:a156c684c91ea7d62626509bce3cb4e1d9ed5c4d978f7b4352658f96a4c26b4a |
| cargo | untrusted | 0.9.0 | ISC | untagged | 89c8b8415f692d3803d183fc5fbf9ec08a6adcf4 | sha256:8ecb6da28b8a351d773b68d5825ac39017e680750f980f3a1a85cd8dd28a47c1 |
| cargo | utf-8 | 0.7.6 | MIT OR Apache-2.0 | untagged | 9b4165786edaea2ef9cf48f75756537eacf7f20d | sha256:09cc8ee72d2a9becf2f2febe0205bbed8fc6615b7cb429ad062dc7b7ddd036a9 |
| cargo | vcpkg | 0.2.15 | MIT/Apache-2.0 | vcpkg-rs-0.2.15 | e7d37e095ef2aa85c80242aa3850d442832b7b54 | sha256:accd4ea62f7bb7a82fe23066fb0957d48ef677f6eeb8215f372f52e48bb32426 |
| cargo | version_check | 0.9.5 | MIT/Apache-2.0 | v0.9.5 | d77ef9f27cc336719b2d839d09ee6635dd22f758 | sha256:0b928f33d975fc6ad9f86c8f283853ad26bdd5b10b7f1542aa2fa15e2289105a |
| cargo | wasi | 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | 0.11.1 | f136a81add9706ed0b36ac3c4b0da943de8e690d | sha256:ccf3ec651a847eb01de73ccad15eb7d99f80485de043efb2f370cd654f4ea44b |
| cargo | wasip2 | 1.0.1+wasi-0.2.4 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | 0.14.6 | 3da562c06214feafc14d37bf290671636caa6718 | sha256:0562428422c63773dad2c345a1882263bbf4d65cf3f42e90921f787ef5ad58e7 |
| cargo | wasm-bindgen | 0.2.130 | MIT OR Apache-2.0 | 0.2.130 | c93b8ae848d4d9e6beaeaf9516e18a7cadd818a2 | sha256:a0181c14ddd6c7b8b0b0132a5f1ea2f32be0d893cd3ea97b6e3b28886b8a3d1c |
| cargo | wasm-bindgen-macro | 0.2.130 | MIT OR Apache-2.0 | untagged | c93b8ae848d4d9e6beaeaf9516e18a7cadd818a2 | sha256:6e931a02a39abdbf66966fc35902b5ed58344750a70885bed4ebb3d8eaf28ed9 |
| cargo | wasm-bindgen-macro-support | 0.2.130 | MIT OR Apache-2.0 | untagged | c93b8ae848d4d9e6beaeaf9516e18a7cadd818a2 | sha256:2ca4b54280e455bd831e33a6b8e734baf432fe63fbc35c42ac14ce67a043a53a |
| cargo | wasm-bindgen-shared | 0.2.130 | MIT OR Apache-2.0 | untagged | c93b8ae848d4d9e6beaeaf9516e18a7cadd818a2 | sha256:3b1f9c3798725016c6ee5f2f57869ec0831e8bbc0ab0310a86e787e97f41389e |
| cargo | windows-link | 0.2.1 | MIT OR Apache-2.0 | untagged | d468916ac27a36fb8a12bafc1bf5c0ec2fe92238 | sha256:f0805222e57f7521d6a62e36fa9163bc891acd422f971defe97d64e70d0a4fe5 |
| cargo | windows-sys | 0.52.0 | MIT OR Apache-2.0 | 0.52.0 | 3a605cba064b26f2a198ac58085f8c8836f47c38 | sha256:282be5f36a8ce781fad8c8ae18fa3f9beff57ec1b52cb3de0789201425d9a33d |
| cargo | windows-sys | 0.59.0 | MIT OR Apache-2.0 | 0.59.0 | 308e08ec259027ebbef11b8ef838923626bf821e | sha256:1e38bc4d79ed67fd075bcc251a1c39b32a1776bbe92e5bef1f0bf1f8c531853b |
| cargo | windows-sys | 0.61.2 | MIT OR Apache-2.0 | untagged | 32c3144490c016fe496a0aed769bce60987a2e9d | sha256:ae137229bcbd6cdf0f7b80a31df61766145077ddf49416a728b02cb3921ff3fc |
| cargo | windows-targets | 0.52.6 | MIT OR Apache-2.0 | 0.58.0 | db06b51c2ebb743efb544d40e3064efa49f28d38 | sha256:9b724f72796e036ab90c1021d4780d4d3d648aca59e491e6b98e725b84e99973 |
| cargo | windows_aarch64_gnullvm | 0.52.6 | MIT OR Apache-2.0 | 0.58.0 | db06b51c2ebb743efb544d40e3064efa49f28d38 | sha256:32a4622180e7a0ec044bb555404c800bc9fd9ec262ec147edd5989ccd0c02cd3 |
| cargo | windows_aarch64_msvc | 0.52.6 | MIT OR Apache-2.0 | 0.58.0 | db06b51c2ebb743efb544d40e3064efa49f28d38 | sha256:09ec2a7bb152e2252b53fa7803150007879548bc709c039df7627cabbd05d469 |
| cargo | windows_i686_gnu | 0.52.6 | MIT OR Apache-2.0 | 0.58.0 | db06b51c2ebb743efb544d40e3064efa49f28d38 | sha256:8e9b5ad5ab802e97eb8e295ac6720e509ee4c243f69d781394014ebfe8bbfa0b |
| cargo | windows_i686_gnullvm | 0.52.6 | MIT OR Apache-2.0 | 0.58.0 | db06b51c2ebb743efb544d40e3064efa49f28d38 | sha256:0eee52d38c090b3caa76c563b86c3a4bd71ef1a819287c19d586d7334ae8ed66 |
| cargo | windows_i686_msvc | 0.52.6 | MIT OR Apache-2.0 | 0.58.0 | db06b51c2ebb743efb544d40e3064efa49f28d38 | sha256:240948bc05c5e7c6dabba28bf89d89ffce3e303022809e73deaefe4f6ec56c66 |
| cargo | windows_x86_64_gnu | 0.52.6 | MIT OR Apache-2.0 | 0.58.0 | db06b51c2ebb743efb544d40e3064efa49f28d38 | sha256:147a5c80aabfbf0c7d901cb5895d1de30ef2907eb21fbbab29ca94c5b08b1a78 |
| cargo | windows_x86_64_gnullvm | 0.52.6 | MIT OR Apache-2.0 | 0.58.0 | db06b51c2ebb743efb544d40e3064efa49f28d38 | sha256:24d5b23dc417412679681396f2b49f3de8c1473deb516bd34410872eff51ed0d |
| cargo | windows_x86_64_msvc | 0.52.6 | MIT OR Apache-2.0 | 0.58.0 | db06b51c2ebb743efb544d40e3064efa49f28d38 | sha256:589f6da84c646204747d1270a2a5661ea66ed1cced2631d546fdfb155959f9ec |
| cargo | wit-bindgen | 0.46.0 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | v0.46.0 | 4c0e9a4edb73efb7b41758562eb0055c0e99cf92 | sha256:f17a85883d4e6d00e8a97c586de764dabcc06133f7f1d55dce5cdc070ad7fe59 |
| cargo | yasna | 0.5.2 | MIT OR Apache-2.0 | untagged | b7e65f9a4c317494cce2d18ea02b3d6eaaea7985 | sha256:e17bb3549cc1321ae1296b9cdc2698e2b6cb1992adfa19a8c72e5b7a738f44cd |
| cargo | zerocopy | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | v0.8.66 | 6ad9091bae1e9e2d7007c3c77ee85a3386e688e2 | sha256:cba8a86aee14fc8cc6c208af60854b3d4ab7185a9a369a12c648faa2716ff42a |
| cargo | zerocopy-derive | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | v0.8.66 | 6ad9091bae1e9e2d7007c3c77ee85a3386e688e2 | sha256:f89bca3b96ceb3cfcb4572790402f977442270d252b9a8504ebc258760c55f94 |
| cargo | zeroize | 1.8.1 | Apache-2.0 OR MIT | untagged | 7050a8402b44344023cd8d27fe6e0e4055d6bdde | sha256:ced3678a2879b30306d323f4542626697a464a97c0a07c9aebf7ebca65cd4dde |

Cargo rows come from `Cargo.lock` (artifact digest = the crates.io `.crate` SHA-256) and each crate's `.cargo_vcs_info.json` (commit). Tag is the upstream git tag that points at that commit, from `git ls-remote --tags` on 9 Dec 2026; `untagged` means no tag on the upstream repository points at the published commit, or the repository could not be reached. `fallible-streaming-iterator 0.1.9` was published without VCS info; its commit is the one its upstream `v0.1.9` tag points to. Not yet in this table: the SwiftPM packages pinned in `apps/mac/Package.resolved` and the vendored CodeMirror bundle in `web/surface/vendor/` (notices in `web/surface/vendor/THIRD-PARTY-NOTICES.txt`); extending the check to them is T91.

The T02 starters have zero third-party libraries. KnoblerKit is a first-party Swift package with zero package dependencies.

## Build tooling

| Component | Tag | Commit | Artifact digest | License |
|---|---|---|---|---|
| XcodeGen | 2.46.0 | `8445e778451c7e44237b90281bde622d764b0084` | `sha256:4d9e34b62172d645eed6457cac13fc222569974098ef4ee9c3368bedf0196806` | MIT |

The digest covers the upstream [XcodeGen 2.46.0 release archive](https://github.com/yonaskolb/XcodeGen/releases/tag/2.46.0) named `xcodegen.zip`. The [pinned license](https://github.com/yonaskolb/XcodeGen/blob/8445e778451c7e44237b90281bde622d764b0084/LICENSE) is MIT, copyright (c) 2018 Yonas Kolb. Full local CI uses the installed pinned version when Xcode is available.

The [XcodeGen MIT notice](licenses/XcodeGen-2.46.0.txt) reproduces the upstream license at the pinned commit. XcodeGen generates build projects and is used as development tooling. The shipped inventory covers the KNOBLER product. When a task adopts a dependency, record its resolved version, SPDX license, upstream tag and full commit, the SHA-256 of the artifact actually used, and its applicable notices. Review the resolved transitive inventory of the build being distributed.
