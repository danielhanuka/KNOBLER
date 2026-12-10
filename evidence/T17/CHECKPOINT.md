# Checkpoint T17 — 2026-12-06 — Grok 4.7 reviewer
## Done
- Rebuilt KnoblerKit, KnoblerMac, and the Knobler executable with `swiftc` (Swift 5 and Swift 6 typecheck) at `5551109472c615ef32db3183dd24c2cd509866ac`. `swift build` / `swift test` stop on seatbelt EPERM around Foundation atomic writes; details are in `evidence/T17/REVIEW.md`.
- MAC-01: KnoblerKitTests 9/9 and KnoblerMacTests 6/6 passed, including the kcp-mock owner scenario and relaunch persistence.
- HEB-01: Hebrew catalog, corpus, and Mac RTL audit tests passed. `python3 fixtures/hebrew/test_fixtures.py -v` passed. Interactive GUI checks are unverified and deferred to T24 by the Accept line.
- Adversarial suite (blank send, `not_authorized`, exact-byte relaunch, second STOP, overlapping send, cursor reset, event replay) passed.
- Scope: 28 files changed, 0 out of scope.
- Wrote `evidence/T17/REVIEW.md` with `VERDICT: PASS`.

## Next
- Supervisor reads `evidence/T17/REVIEW.md`. No implementer follow-up from this review.

## Decisions
- PASS. The seatbelt blocks `swift build`’s atomic writes; the same CLT compiler built the sources and the Swift Testing suites passed.
- Owner text is restored from the local session file. An event-only replay shows the manager answer only, because `tools/kcp-mock/owner.json` commits `conversation.answered` and not the owner sentence.

## Open questions / blockers
- none

## How to verify what is done
- `evidence/T17/REVIEW.md` ends with `VERDICT: PASS`
- Rerun notes and verbatim Swift Testing output are in that file
