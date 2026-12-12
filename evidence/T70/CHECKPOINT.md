# Checkpoint T70 — 2026-12-10 — Claude Code / claude-sonnet-5-5
## Done
- Accept clause (file and image sent from the phone appear with matching hash): apps/ios/Features/Media/ — AttachmentUpload.swift (hash on phone, resumable chunks, receipt hash check, KCP binding), MediaViews.swift (file importer, camera, model, diff and live-event views), DiffModel.swift, LiveEvents.swift, MediaCopy.swift. 15 tests pass (evidence/T70/test-output.txt).
## Attempt 2
- Attempt 1 stopped on `scripts/ci.sh --fast` (knobler-learn `intel` test, a Rust crate T70 does not touch). Rerun alone it passes 7/7; the full fast run is recorded in REPORT.md.
- Fixes found in self-review: DiffParser mangled paths containing `b/` and read removed `-- x` / added `++i` lines as headers (now hunk-count based); uploader could loop forever on a daemon that does not advance (now `stalled`); same file twice duplicated a list row; stale progress text; missing photo-library picker (`PhotosPicker`); MIME from file extension; `task_id` sent on `attachment.finish`.
## Next
- Review. Lead: wire `AttachmentSheet` into PhoneRootView, move MediaTests.swift into apps/ios/Tests/KnoblerIOSTests, expose attachment.* RPC (see REPORT Requests).
## Decisions
- Tests live in evidence/T70 because apps/ios/Tests is outside the write paths; run-tests.sh builds them.
- Chunk 32 KiB raw so base64 + envelope stays under the 64 KiB phone frame.
## Open questions / blockers
- Daemon has no attachment.* RPC yet (T75 report); the loopback test double mirrors crates/knoblerd/src/media.
## How to verify what is done
- `TMPDIR=<writable dir>/ evidence/T70/run-tests.sh` -> "iPhone SDK type-check: ok", 10 tests passed

## Review attempt 4 — 2026-12-10 — Claude Code / claude-opus-5-5 (reviewer)
- Reran evidence/T70/run-tests.sh at ee1aba8: 13/15 pass; image tests fail in this sandbox on `Data.write(options: .completeFileProtection)` (EPERM). Patched copy without that option in scratch: 15/15 + 2 reviewer probes pass. Scope: 0 out of scope. Verdict in REVIEW.md.
