# Remote link dependencies

No new crate. The link uses the pairing stack already noticed in `crates/knobler-policy/src/pairing/THIRD_PARTY.md`: `aws-lc-rs`, `rcgen`, `rustls`, `sha2`, `time`, and `zeroize`.

`iroh 1.6.0` and `iroh-relay 1.6.0` were measured in `evidence/T36/` and are not linked. Their resolved tree includes Unicode-3.0 (`icu_*` through `idna`) and CDLA-Permissive-2.0 (`webpki-roots`). Neither identifier is on the allow-list in `scripts/license_check.py`.
