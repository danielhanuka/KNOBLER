# Storage dependencies

The digests below are SHA-256 of the registry packages. Commit IDs are from each package's Cargo VCS metadata. Release tags were checked against the upstream Git remotes where available.

| Package | Upstream release and commit | Registry package SHA-256 | Upstream notice files |
| --- | --- | --- | --- |
| `rusqlite 0.39.0` | `v0.39.0` → `2a1790a69107cd03dae85d501dcbdb11c5b32ef3` | `a0d2b0146dd9661bf67bb107c0bb2a55064d556eeb3fc314151b957f313bcd4e` | `LICENSE` (MIT) |
| `libsqlite3-sys 0.37.0` | rusqlite `v0.39.0` → `2a1790a69107cd03dae85d501dcbdb11c5b32ef3` | `b1f111c8c41e7c61a49cd34e44c7619462967221a6443b0ec299e0ac30cfb9b1` | `LICENSE` (MIT), `sqlite3/sqlite3.c` (SQLite public-domain dedication) |
| `sha2 0.10.9` | `sha2-v0.10.9` → `82c36a428f8d6f05f3bfccdedb243e9d1f85359d` | `a7507d819769d01a365ab707794a4084392c824f54a7a6a7862f8c3d0892b283` | `LICENSE-MIT`, `LICENSE-APACHE` |
| `tempfile 3.23.0` | `v3.23.0` → `fe9f4a305b785abd1f4f912c8304bcc90024f695` | `2d31c77bdf42a745371d260a26ca7163f1e0924b64afa0b688e61b5a9fa02f16` | `LICENSE-MIT`, `LICENSE-APACHE` |
| `unicode-normalization 0.1.25` | Registry release `0.1.25` → `5a69b3bafb625caccdec7871a42bed0d9a6604d1` (no matching Git tag found) | `5fd4f6878c9cb28d874b009da9e8d183b5abc80117c40bbd187a1fde336be6e8` | `COPYRIGHT`, `LICENSE-MIT`, `LICENSE-APACHE` |

The bundled SQLite amalgamation identifies release `version-3.51.3` and Fossil check-in `737ae4a34738ffa0c3ff7f9bb18df914dd1cad163f28fd6b6e114a344fe6d618`. The bundled `sqlite3.c` has SHA-256 `9512509b1bccb7461f79bea8aad6280ae4699e925fa4804381b71f59e7efb0c5`. SQLite 3.51.3 includes the WAL-reset fix. The linked source ID and compile options are recorded in the acceptance report. [SQLite release 3.51.3](https://sqlite.org/releaselog/3_51_3.html)
