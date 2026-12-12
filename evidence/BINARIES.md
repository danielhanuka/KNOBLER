# Binary build outputs in evidence

Build outputs that sessions once committed under `evidence/` (release archives of `phase2-rc1` in `T22/artifacts/`, the `dylib`, `dSYM` and `swiftmodule` files of `T30`, and a reviewer's Cargo target directory under `T119/.review-target/`) were taken out of the tree on 12 Dec 2026. Their names and SHA-256 digests stay in the reports and in `SHA256SUMS`; the files themselves stay in the private repository's history and are reproducible from the tags.

Retrieve one: `git show ee21c20:<path> > <file>` (for example `git show vidence/T22/artifacts/SHA256SUMS` lists the rc1 archives). `.gitignore` now keeps build output out of evidence folders.
