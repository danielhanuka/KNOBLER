# Review T33

Reviewer: Sonnet 5.5 (implementer: grok:default). Branch task-T33, HEAD f1914b1.

## Accept clause 1: headless snapshot tests of the corpus pass in the sandbox; copied text round-trips byte-exact
Command: `npm --prefix web/surface test`
Output: `headless snapshots: 21 corpus fixtures, markdown CRLF, partial copy, 9 Hebrew errors; copy bytes match; bundle .../.knobler-dev/tmp/T33/knobler-surface` (exit 0; the build fell back to TMPDIR because dist is not writable, as designed).
Also: `python3 fixtures/hebrew/test_fixtures.py` -> 3 tests OK. `python3 scripts/plan.py scope T33` -> 18 files changed, 0 out of scope. CHECKS.txt: PASS.

## Adversarial cases (run on a copy under $TMPDIR; the worktree source is read-only to me)
- Mutation: replaced the `<bdi>` isolate at render.js:79 with plain text. The suite failed (`AssertionError: path: isolates`). The snapshots detect lost isolation.
- Mutation: changed the multi-block copy join from `\n` to `\r\n`. The suite still passed. No fixture selects across blocks, so the cross-block join is untested. Minor gap; it is documented as LF.

## Observations
- The "headless DOM" is a hand-written emulation (test/dom.mjs), and the copy handler is driven through that emulation. It is a structural and byte check, not a layout-engine check. The report says so openly.
- Safari vs desktop browser comparison is accepted in T20 (browsers.mjs exists, not run here). That is in line with the Accept clause.
- HEB-02 and HEB-01 device checks (VoiceOver, OS paste, glyph order) are unverified, and the report marks them as such.
- Terminal fixture is intentionally not rendered by this surface.

## Defects
None blocking. Gap: cross-block copy join is not covered by tests.

VERDICT: PASS
