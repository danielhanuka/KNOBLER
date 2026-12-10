# T95 Outside-Sandbox Verification (Lead/Owner)

- Timestamp: 2026-12-09 14:18 +02:00
- Worktree: `/Users/owner/Developer/KNOBLER-wt/T95` (branch `task-T95`)

## 1. Outside-Sandbox SwiftPM Build & Tests (`apps/mac`)

Commands:
```sh
cd /Users/owner/Developer/KNOBLER-wt/T95
swift build --package-path apps/mac --scratch-path target/mac-spm
swift test --package-path apps/mac --scratch-path target/mac-spm
```

Deciding output:
```text
Build complete! (0.28 שנ׳)
Build complete! (0.28 שנ׳)
✔ Test run with 19 tests in 6 suites passed after 0.913 seconds.
```

## 2. Outside-Sandbox Fast CI & Scope Check

Commands:
```sh
cd /Users/owner/Developer/KNOBLER-wt/T95
TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T95/ sh scripts/ci.sh --fast
python3 scripts/plan.py scope T95
```

Deciding output:
```text
✔ Test run with 19 tests in 6 suites passed after 0.914 seconds.
ci: ok   mac test (3s)
100 tasks (70 done), 103 requirements, 17 agents, 0 errors
ci: ok   plan validate (0s)
libintl scan: 439 binaries
ci: ok   libintl scan (REL-06) (14s)
ci: ok   libintl scan selftest (15s)
ci: PASS in 151s (--fast)
32 files changed, 0 out of scope
```

Note: `scripts/ci.sh` now skips `swift build`/`swift test` on `apps/mac` only when running inside a nested Seatbelt sandbox (`sandbox-exec -p '(version 1)(allow default)' /usr/bin/true` fails), because macOS SwiftPM's XCBuildData atomic writes fail with EPERM inside nested Seatbelt; outside Seatbelt, `ci.sh --fast` builds and tests `apps/mac` in full.

Result: **PASS** (exit 0).
