# Review T22 — OpenCode / GPT-6 Luna (implementer: claude:sonnet)

1. **Rebuilt from the clean tagged revision**

   The task branch under review is `99eb32302c2806ed8c1834981da8695ebb265917`; the release tag is `phase2-rc1` → `bf516259b1f6b01dae60520d4493fc641e69bc1f` (parent `7a2e5f008edef3954a1d099850d401114e2e9eb6`). I created a source snapshot with `git archive` from that tag (no `.git` directory or working-tree modifications in the snapshot).

   - `git rev-parse 'phase2-rc1^{commit}'` → `bf516259b1f6b01dae60520d4493fc641e69bc1f`
   - `cargo build --release --workspace --locked` → `Finished release profile [optimized] target(s) in 30.21s`
   - `npm --prefix web run build` →
     ```
     > build
     > node scripts/run-all.mjs build

     Built dist/index.html, dist/surface.js and dist/surface.css
     ```
   - `python3 scripts/license_check.py` → `license check: ok (allowlist and SBOM notices match)`
   - `python3 scripts/license_check.py --selftest` → `license selftest: PASS (seeded GPL workspace dependency rejected)`

   I also attempted a full `bash scripts/ci.sh` on the snapshot. Its license gate, cargo build, web build, plan validation, contract drift, seeded-GPL selftest, advisories and libintl checks passed, but the full rerun did not pass: the nested snapshot path made the daemon test's Unix socket path too long, the selftest recursively copied the temporary directory, and nested Xcode/Swift operations were denied by Seatbelt. I discarded the 2.3-GB temporary source/build tree afterward. The lead's separate outside-sandbox log `ci-full-phase2-rc1.txt` records `ci: PASS in 218s`; I do not present that as my rerun.

   Mac rebuild attempt: `PATH="$HOME/.local/bin:$PATH" xcodegen generate --spec apps/mac/project.yml` exited 1:
   ```
   Error Domain=NSCocoaErrorDomain Code=513 ... folder “T” ...
   NSFilePath=/var/folders/1f/_tl9lkq51j18n23q41ym438c0000gn/T/... Operation not permitted
   ```
   The exact captured output is in `evidence/T22/xcodegen-rerun.txt`. This is the sandbox denying XcodeGen's system-temp write, not a build failure attributable to source.

2. **Task `Accept:` clause rerun**

   Clause: “tagged clean build artifacts with SBOM and notices matching the tag are in `evidence/T22/`; install, launch and signing expiry are an owner step in T23.”

   - `git tag --points-at phase2-rc1` → `phase2-rc1`; `git show -s --format='tag target %H%nparent %P%nsubject %s' phase2-rc1` →
     ```
     tag target bf516259b1f6b01dae60520d4493fc641e69bc1f
     parent 7a2e5f008edef3954a1d099850d401114e2e9eb6
     subject lead: unblock T22 release build (D-14, D-15)
     ```
   - `cd evidence/T22/artifacts && shasum -a 256 -c SHA256SUMS` → all five listed files reported `OK` (Mac app zip, daemon binaries tarball, web tarball, SBOM, notices).
   - `git show phase2-rc1:docs/THIRD_PARTY_NOTICES.md | shasum -a 256` →
     `0f96de1a88e40e1de9e58e63c49c550a8e473c26b9ca0781f2f4c8660f326777  -`
   - `shasum -a 256 evidence/T22/artifacts/THIRD_PARTY_NOTICES.md` → same digest:
     `0f96de1a88e40e1de9e58e63c49c550a8e473c26b9ca0781f2f4c8660f326777`
   - From the tag snapshot, `python3 scripts/license_check.py --sbom > sbom-rerun.json; cmp -s sbom-rerun.json evidence/T22/artifacts/sbom.json` → `SBOM_EXIT=0 SBOM_CMP_EXIT=0`; both SHA-256 values were `ec3f67cb28c2c519ea9af27b8bc2691967775439574bc2c2c1628fcb9805437a`.
   - Extracted the Mac app zip and ran `codesign --verify --deep --strict Knobler.app` → exit 0. `codesign -dv --verbose=4` reported `Format=app bundle with Mach-O thin (arm64)`, `Signature=adhoc`, `TeamIdentifier=not set`. This independently verifies the included app signature, not an owner install/launch.

   **Result: pass for this task clause.** The tagged artifacts are present, their checksums verify, the regenerated tag SBOM matches byte-for-byte, the notices equal the tag's notice file, and the Mac bundle's ad-hoc signature verifies. I could not repeat the Mac compile inside Seatbelt; the already-produced app artifact is independently inspectable. T23 install/launch/expiry is explicitly deferred by the clause.

   Requirement-level acceptance checks:
   - REL-02 CI rejection probe: `python3 scripts/license_check.py --selftest` produced `license selftest: PASS (seeded GPL workspace dependency rejected)`. The real tagged inventory check produced `license check: ok (allowlist and SBOM notices match)`.
   - REL-02 coverage gap: this SBOM has 164 Cargo components, while the tag also tracks `apps/mac/Package.resolved` and `web/surface/vendor/package-lock.json`. The lead's `LEAD_BUILD.md` notes SwiftPM and vendored CodeMirror SBOM coverage remains open (T91); some SwiftPM notices are also still absent. This is open at requirement level, outside the narrow T22 artifact/tag-match clause; it must not be mistaken for a complete shipped-target inventory.
   - REL-01 owner step: no `/Applications` install, first launch, expiry measurement, or iPhone install was performed. These are T23 / iPhone-phase work, not this task's acceptance clause.

3. **Scope**

   `python3 scripts/plan.py scope T22`:
   ```
   19 files changed, 0 out of scope
   ```
   All reviewer-created files and temporary evidence were confined to `evidence/T22/**`.

4. **Adversarial probe**

   The tagged license selftest injects a GPL workspace dependency and asserts rejection; rerun result: `license selftest: PASS (seeded GPL workspace dependency rejected)`. I also compared the tag's full notice file and regenerated SBOM byte-for-byte rather than trusting their co-located checksums alone.

5. **Defects / requests**

   - **Open at requirement level (REL-02; tracked for T91):** SBOM scope excludes the tagged SwiftPM and vendored CodeMirror lockfiles, so passing the Cargo inventory check does not establish an exhaustive SBOM for every shipped target. Add these ecosystems and their notice entries before claiming full REL-02 completion.
   - **Evidence hygiene, non-blocking for this clause:** `evidence/T22/artifacts/codesign.txt:1` contains an absolute local home-directory path. Prefer a sanitized app-relative path in future evidence.
   - **Sandbox limitation:** to repeat the Mac build outside this sandbox, the lead must run `PATH="$HOME/.local/bin:$PATH" xcodegen generate --spec apps/mac/project.yml` and the tagged `xcodebuild ... -skipPackagePluginValidation build` from `LEAD_BUILD.md` in an authorized unsandboxed checkout. This is not a blocker to checking the present artifact files.

VERDICT: PASS
