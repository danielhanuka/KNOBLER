# Report T33

1. Task, branch `task-T33`, base `5d239c922e2d79e9b6b6813b363652aae9d8418b`, HEAD `f07716fe4ff9898cdbb9eb321ab2f489105c2ca3`, Grok 4.7.
2. Environment: Apple M3 Pro, 18 GB (`hw.memsize` 19327352832), macOS 27.2.1 (26B131), arm64. Node v24.23.0. Apple Swift 6.4.2 was installed and not used by the sandbox check.

3. Acceptance

### Headless snapshot tests of the corpus pass in the sandbox, and copied text round-trips byte-exact in tests

The previous check failed because `web/surface/build.mjs` wrote `web/surface/dist/index.html` (EPERM in the review sandbox) and because the test launched Chrome. The review profile allows `$TMPDIR` and `/private/tmp`, not `web/surface/dist`. The suite now mounts the offline bundle on a headless DOM, compares render snapshots with `web/surface/test/corpus.snap.json`, and checks copy bytes. Chrome and WKWebView are not started. If `dist` cannot be written, the same bundle is written under `$TMPDIR/knobler-surface`.

Command: `npm --prefix web run --silent test`

```text
headless snapshots: 21 corpus fixtures, markdown CRLF, partial copy, 9 Hebrew errors; copy bytes match; bundle dist
✔ skeleton (0.313625ms)
ℹ pass 1
ℹ fail 0
```

Result: pass. Twenty-one non-terminal fixtures matched direction, isolate text, and `copy_utf8_hex`. The terminal fixture is not rendered here. Markdown CRLF and the mixed-direction partial selection `תח הקובץ (src/שלו` matched. All nine Hebrew KCP errors matched the catalog, including the unknown-kind fallback.

Command, dist made non-writable and `TMPDIR=/private/tmp` (a path the review profile allows):

```text
chmod -R a-w web/surface/dist
TMPDIR=/private/tmp/ npm --prefix web run --silent build
TMPDIR=/private/tmp/ npm --prefix web run --silent test
```

```text
Built offline bundle in /private/tmp/knobler-surface (web/surface/dist is not writable)
build exit 0
headless snapshots: 21 corpus fixtures, markdown CRLF, partial copy, 9 Hebrew errors; copy bytes match; bundle /private/tmp/knobler-surface
✔ skeleton (0.290292ms)
ℹ pass 1
ℹ fail 0
test exit 0
```

`cmp` of `web/surface/src/surface.css` and `/private/tmp/knobler-surface/surface.css` produced no output. Owner write permission on `dist` was restored afterward.

Result: pass for the write denial the last check hit. `writeBundle` treats both `EPERM` and `EACCES` as a reason to use the temp directory. This session cannot apply the review profile itself:

```text
sandbox-exec: sandbox_apply: Operation not permitted
exit 71
```

That nested `sandbox-exec` is unverified. `sh scripts/ci.sh --fast` outside the profile passed:

```text
ci: ok   cargo build (0s)
ci: ok   cargo test (1s)
ci: ok   web build (0s)
ci: ok   web test (1s)
ci: ok   plan validate (0s)
ci: PASS in 2s (--fast)
```

`python3 scripts/plan.py scope T33` printed `15 files changed, 0 out of scope`. `git diff --check` produced no output.

### Safari versus the desktop browser is accepted in T20

Not run. `web/surface/test/browsers.mjs` still loads the offline page in WKWebView and Chrome and compares glyph order. `npm test` does not invoke it. Result: unverified here, deferred to T20.

### HEB-02 and HEB-01

Headless DOM on this Mac, Node v24.23.0. No screenshots. Visual glyph order, VoiceOver, the Hebrew keyboard, Dynamic Type, contrast, and the OS clipboard were not run.

| Surface | Check | Result |
| --- | --- | --- |
| Chat, Markdown, list, table, code, diff | Snapshot structure, `dir`, and isolates for every applicable fixture | Pass in `npm --prefix web run test` |
| Chat and list and table | First strong character matches `fixtures/hebrew/corpus.json` | Pass. `dir="auto"`; the layout engine's computed style is T20 |
| Code and diff | LTR block, diff paths isolated, copy is the source | Pass. `text-align: start` with `dir="ltr"` |
| Copy | Fixture `copy_utf8_hex`, Markdown CRLF, partial path selection | Pass in the headless copy handler. OS paste unverified |
| Rendering aids | No bidi controls in the DOM text | Pass |
| Chrome direction | Root `dir="rtl"` `lang="he"`, no physical `left`/`right` in the renderer or CSS | Pass |
| Hebrew KCP errors | All nine kinds, three fields, unknown kind falls back to `invalid` | Pass |
| Keyboard, VoiceOver, largest text, contrast, native paste | Device checks | Unverified |
| Terminal | Corpus fixture | Not this surface |
| Safari, Chrome, physical iPhone | Same corpus | Unverified (T20) |

`python3 fixtures/hebrew/test_fixtures.py -v`:

```text
test_catalog_covers_kcp (__main__.HebrewFixturesTest.test_catalog_covers_kcp) ... ok
test_catalog_messages (__main__.HebrewFixturesTest.test_catalog_messages) ... ok
test_corpus (__main__.HebrewFixturesTest.test_corpus) ... ok

----------------------------------------------------------------------
Ran 3 tests in 0.001s

OK
```

4. Fixture hashes

```text
d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3  fixtures/hebrew/corpus.json
dedfe4e5ef649addc9a4dc563579123d01d0107e831b7136198a33ac2af1999c  fixtures/hebrew/messages.json
```

5. Files

- `web/surface/src/index.js` mounts the surface, resolves Hebrew KCP errors, and copies from source offsets.
- `web/surface/src/render.js` renders isolated chat, Markdown, lists, tables, code, and diffs.
- `web/surface/src/surface.css` sets RTL chrome, logical alignment, and diff colors.
- `web/surface/build.mjs` builds the CSP offline page and writes `dist` or `$TMPDIR/knobler-surface`.
- `web/surface/package.json` emits the bundle with `node build.mjs --emit`.
- `web/surface/.gitignore` ignores `dist`.
- `web/surface/README.md` documents the host API and the headless check.
- `web/surface/skeleton.test.js` removes the placeholder assertion.
- `web/surface/test/run.mjs` runs the headless snapshot and byte-exact copy checks.
- `web/surface/test/dom.mjs` is the DOM used by those checks.
- `web/surface/test/corpus.snap.json` stores the render snapshots.
- `web/surface/test/browsers.mjs` keeps the WKWebView and Chrome comparison for T20.
- `web/surface/test/probe.js` is the in-page probe for that comparison.
- `web/surface/test/webkit.swift` loads the offline page in WKWebView.
- `web/surface/test/clipboard.mjs` writes the Hebrew native-paste page, including when `dist` is not writable.
- `evidence/T33/CHECKPOINT.md` and `evidence/T33/REPORT.md` record this attempt.

6. Requests

- Nested `sandbox-exec` from this session returned `sandbox-exec: sandbox_apply: Operation not permitted`. The supervisor's own review-profile run of `sh scripts/ci.sh --fast` is the confirmation.
- No contract change. No product edit outside the task paths.
- MEMORY: The review sandbox cannot write `web/surface/dist` (EPERM) or start Chrome; Surface Kit's build must fall back to `TMPDIR` and its test must stay headless.

7. Open risks and the next action

Glyph order, punctuation placement, and table column position are expressed with `dir` and `<bdi>` and checked as structure. A layout engine has not compared them in this attempt; T20 owns that comparison. VoiceOver, the Hebrew keyboard, Dynamic Type, contrast, and OS paste remain unverified. P11 and P16 were not measured. The next action is the supervisor check.
