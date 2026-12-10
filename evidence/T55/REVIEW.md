# Review T55 — Grok 4.7 (implementer: manual:claude-api-sonnet)

1. Rebuilt from the task branch at `e0b71323612ff43b6ede58473ef18ee219dc92de`:
   - `swift --version` → Apple Swift 6.4.2 (swiftlang-6.4.2.1.9), target arm64-apple-macosx27.2.0
   - `sh evidence/T55/verify.sh /tmp/t55-review` → exit 0
   - `build swift5: ok`
   - `typecheck swift6: ok`
   - `Test run with 6 tests in 2 suites passed after 3.190 seconds.`
   - `Test run with 6 tests in 3 suites passed after 0.125 seconds.`
   - Supervisor `evidence/T55/CHECKS.txt` records `ci: PASS in 80s (--fast)`. I did not rerun `scripts/ci.sh`.

2. Each `Accept:` clause rerun by me. Command: `sh evidence/T55/verify.sh /tmp/t55-review`

   - Clause: preview reloads on change. pass
     - `Editing an asset of a local page reloads the hosted preview` passed after 1.037 seconds.
     - `A committed daemon event reloads the hosted HTTP preview; no event, no reload` passed after 1.454 seconds.
     - `Source changes call WKWebView.reloadFromOrigin exactly once without duplicate SwiftUI loads` passed after 0.120 seconds.
   - Clause: no cookies or profile shared among the three contexts. pass
     - `Embedded, owner, and disposable-test cookie stores share no cookies or profile storage` passed after 0.273 seconds.
     - `Cookies set in one context are never sent by another, as seen by the server` passed after 0.698 seconds.
   - Deciding lines, verbatim:

```
build swift5: ok
typecheck swift6: ok
✔ Test "Source changes call WKWebView.reloadFromOrigin exactly once without duplicate SwiftUI loads" passed after 0.120 seconds.
✔ Test "Embedded, owner, and disposable-test cookie stores share no cookies or profile storage" passed after 0.273 seconds.
✔ Test "Editing an asset of a local page reloads the hosted preview" passed after 1.037 seconds.
✔ Test "A committed daemon event reloads the hosted HTTP preview; no event, no reload" passed after 1.454 seconds.
✔ Test "Cookies set in one context are never sent by another, as seen by the server" passed after 0.698 seconds.
✔ Test run with 6 tests in 2 suites passed after 3.190 seconds.
✔ Test run with 6 tests in 3 suites passed after 0.125 seconds.
```

3. Scope: `python3 scripts/plan.py scope T55`

```
12 files changed, 0 out of scope
```

   That measurement is the committed task diff. Reviewer writes after it are `evidence/T55/CHECKPOINT.md` and `evidence/T55/REVIEW.md` only.

4. Adversarial probe. The shipped cookie test builds the owner and disposable stores inside the test. I compiled `/tmp/t55_adversarial.swift` against `/tmp/t55-review/libKnoblerMac.dylib` and hosted real `PreviewFeatureView`s.

   - Editor-style save: write a sibling temp file and `rename` it onto the previewed HTML. `LivePreviewModel.reloadRevision` advanced. A rename outside that directory left the revision unchanged. `open(url:)` onto a second directory stopped reloads from the first directory and reloaded on a save in the second. A hosted WebKit view of that file showed title `B2`, then two renames in the same latency window settled on title `B4` and stayed there. `currentRev` stayed 0. The hosted view's `websiteDataStore.isPersistent` was false.
   - Two hosted previews. The first loaded `/set?v=alpha`. Its live `WKWebView` store was non-persistent, a different object from `WKWebsiteDataStore.default()`, and its cookie `probe` was `alpha`. The second hosted preview loaded `/echo` and its title was `sent[]`. A web view given the first store sent `probe=alpha`. A web view on `.default()` set and sent `probe=fromdefault` and the first store's next echo still lacked `fromdefault`. `document.cookie = js=1` stayed in the preview store. `HTTPCookieStorage.shared` had neither `probe` nor `js`. `localStorage` set in the first store was `ls[]` in the second store and in `.default()`.
   - `strings /tmp/t55-review/libKnoblerMac.dylib` → `strings: no Chrome profile path`. Source under `apps/mac/Features/Preview/` has no `WKWebsiteDataStore.default`, `HTTPCookieStorage`, or Chrome profile path. The preview store is `WKWebsiteDataStore.nonPersistent()` (`PreviewBrowserSession.swift`).
   - First probe run failed before any preview code: Foundation `write(atomically: true)` is denied in this sandbox (`NSCocoaErrorDomain 513`). The rerun used `rename`. Result, verbatim:

```
✔ Test "Atomic save reloads; a write outside the watched directory does not; switching files retargets the watcher" passed after 5.341 seconds.
✔ Test "Hosted preview cookies and localStorage stay out of the default store and a second preview" passed after 0.748 seconds.
✔ Test run with 2 tests in 1 suite passed after 6.090 seconds.
```

   Touching `.default()` logged sandbox denials for `~/Library/WebKit/T55Adversarial/WebsiteData/…`. The atomic-save test hosted a preview and logged none of those lines. Cookie assertions still matched the server's `Cookie` header.

   Open at requirement level (does not change the verdict): a live owner Chrome window, VoiceOver, Dynamic Type, and pixel rendering. The disposable automation profile is AUT-01 / T60. This preview keeps a private in-memory store, so it has no shared on-disk profile for that later browser to attach to.

   Residual request, already in `REPORT.md`: `FeatureModuleRegistry.defaultRegistry()` still installs the planned preview slot. Activation is `registry.register(PreviewFeatureModule())` in a file outside T55 paths. The registration test shows that call replaces the slot.

5. Defects: none.

VERDICT: PASS
