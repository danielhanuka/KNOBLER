# Checkpoint T22 — 2026-12-09 — OpenCode / GPT-6 Luna
## Done
- Task acceptance clause checked against tag `phase2-rc1` (`bf516259b1f6b01dae60520d4493fc641e69bc1f`): artifacts exist in `evidence/T22/artifacts/`; all five `SHA256SUMS` entries verified; artifact notices match the tag's `docs/THIRD_PARTY_NOTICES.md` digest; SBOM regenerated from a clean archive of the tag is byte-identical.
- Independently rebuilt tagged Rust release workspace and web distribution successfully. Re-extracted the Mac app and `codesign --verify --deep --strict` returned exit 0; signature is ad-hoc / arm64 / no TeamIdentifier.
- Adversarial license probe: tagged checker selftest rejected its seeded GPL dependency; checker reports `license check: ok (allowlist and SBOM notices match)`.
- Tried full CI and XcodeGen from the tagged archive. XcodeGen is blocked by sandbox `Operation not permitted` on `/var/folders/.../T`; the full CI rerun also encountered nested-sandbox/temp-path failures. Preserved `evidence/T22/xcodegen-rerun.txt`; no product files were changed.
## Next
- None; independent review is complete in `evidence/T22/REVIEW.md`.
## Decisions
- Judge the single task `Accept:` clause against the artifact files and the tag, not the owner-only T23 install/launch step. Verdict should reflect whether the independently checked artifacts meet that clause; report incomplete SwiftPM and vendored CodeMirror SBOM coverage as an open REL-02 requirement-level issue.
## Open questions / blockers
- Tagged Mac app rebuild cannot be repeated inside this sandbox: XcodeGen writes to system temporary storage and receives `Operation not permitted`. Existing tagged app artifact is verifiable. Owner installation/launch/signing-expiry and iPhone acceptance remain T23/T97 work.
- Final scope check: `python3 scripts/plan.py scope T22` -> `19 files changed, 0 out of scope`.
## How to verify what is done
- `cd evidence/T22/artifacts && shasum -a 256 -c SHA256SUMS` -> all five files `OK`.
- `git show phase2-rc1:docs/THIRD_PARTY_NOTICES.md | shasum -a 256` -> same digest as artifacts `THIRD_PARTY_NOTICES.md`.
- From a clean `git archive phase2-rc1` snapshot: `cargo build --release --workspace --locked`; `npm --prefix web run build`; `python3 scripts/license_check.py`; `python3 scripts/license_check.py --selftest`; `python3 scripts/license_check.py --sbom` -> SBOM byte-equal to artifact SBOM.
- `codesign --verify --deep --strict <extracted Knobler.app>` -> exit 0.
- `python3 scripts/plan.py scope T22` -> `19 files changed, 0 out of scope`.
