# Report T90
1. Task T90, branch `task-T90`, base revision `2b2eb419f31b338fcca297eeffdf9ff57e5bd0e7` (HEAD equals the merge-base with main; the implementation is uncommitted in the working tree), tool Grok 4.7.
2. Environment: Apple M3 Pro, 19327352832 bytes RAM, macOS 27.2.1 (build 26B131), arm64. `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`, `git version 2.56.1`. Builds used `CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T90/target` and `TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T90/`.
3. Acceptance

   Clause: a pinned upstream change is detected, evaluated in an isolated worktree and reported with evidence. LRN-04 accept: a pinned upstream change is detected, evaluated in isolation and reported in Hebrew.

   Command:

   ```
   export CARGO_TARGET_DIR="/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T90/target"
   export TMPDIR="/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T90/"
   cargo test -p knobler-learn --test intel -- --nocapture --test-threads=8
   ```

   Verbatim deciding lines from `pinned_upstream_change_is_detected_evaluated_and_reported_in_hebrew` (full log: `evidence/T90/cargo-test.log`, sha256 `932bbe9b4d1d92ffa548487e37cacd39cb801b97e5a098d31486acc269505204`):

   ```
   worktree "/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T90/.tmpIaoMW5/evaluations/b28dd02894d6737f/tree"
   git rev-parse --is-inside-work-tree
   true
   git rev-parse HEAD
   3d33ab0aa26932937b8e5555a7841fd3bf6e819a
   git rev-parse --git-common-dir
   /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T90/.tmpIaoMW5/evaluations/b28dd02894d6737f/repo/.git
   git status --porcelain --untracked-files=all
   ?? AFTER.txt
   ?? BEFORE.txt
   ?? FINDINGS.txt
   ?? PIN.txt
   ?? REPLAY.txt
   ?? evidence/REPORT.md
   ?? evidence/base_commit.txt
   ?? evidence/excerpt.txt
   ?? evidence/report.json
   EVIDENCE 0d4e2866f401dbccfa2996311f2a2698a22055d43981337d73a7750f6b36ca33
   HEBREW
   מודיעין טכנולוגי
   מקור מוצמד ⁦up-codex⁩ השתנה. המסנן זיהה רישיון (⁦license⁩).
   ההחלטה הקודמת: ⁦pin:aaa111:Apache-2.0:1.0.0:kcp-v0⁩
   ההחלטה החדשה: ⁦block:license:GPL-3.0-only⁩
   ההערכה רצה בעץ עבודה מבודד (worktree) ⁦/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T90/.tmpIaoMW5/evaluations/b28dd02894d6737f/tree⁩.
   הראיה (evidence) ⁦0d4e2866f401dbccfa2996311f2a2698a22055d43981337d73a7750f6b36ca33⁩.
   ההצעה ⁦proposal-b28dd02894d6737f⁩.
   הצילום הקודם נשמר. לא בוצעה החלפה אוטומטית.
   השלב הבא: לבדוק את ההצעה ולאשר או לדחות.
   ```

   Harness result:

   ```
   test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.25s
   EXIT_INTEL 0
   ```

   The same command also printed, from `builtin_catalog_cycle_is_offline_and_within_the_weekly_budget`:

   ```
   builtin pins 30 first baselined 30 second not_modified 30 elapsed_ms 5
   ```

   That 5 ms is the scripted in-process cycle. Live NVD, GitHub, registries, and arXiv were not contacted.

   The offline binary path in `binary_cycle_prints_the_hebrew_report` exited 0 and printed `ALERTS 1`, `block:license:GPL-3.0-only`, `BRIEF 2026-W49`, and `PENDING_ALERTS 1`. Its evidence sha256 for that scenario's `report.json` was `c7e034c9369c0743388bf6870baba739f924379f0f1172e96c99b633dc519d40`.

   Result: pass.

   Whole-crate regression, same environment:

   ```
   cargo test -p knobler-learn -- --test-threads=8
   ```

   ```
   test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
   test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.17s
   test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.50s
   test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.35s
   test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   EXIT_ALL 0
   ```

   Those lines are lib, `main.rs`, academy, compounding, evals, intel, and doc-tests, in that order.

   Hebrew check (surfaces: evaluation `REPORT.md`, phone alert, weekly brief, `IntelError` on the cycle stderr). No screenshot. No device.

   | Surface | Item | Result |
   | --- | --- | --- |
   | evaluation report | inserted pin, token, path, and evidence id are wrapped in U+2066/U+2069 | pass (test asserts U+2066 and the Hebrew above) |
   | evaluation `report.json` | no bidi controls in the evidence JSON | pass (`assert_no_bidi` on `report.json`) |
   | phone alert | title `החלטה השתנתה`; body states the previous snapshot was kept and names the next step | pass (assertions in `pinned_upstream_change_is_detected_evaluated_and_reported_in_hebrew`) |
   | weekly brief | states a phone alert is sent only when a decision changes | pass (binary stdout contains that sentence; `PENDING_ALERTS 1` after one decision change) |
   | `IntelError::Validation("replay-required")` | Hebrew names the refusal, that the active version was kept, and that a matching replay is required | pass (test asserts `הגרסה הפעילה נשמרה` and `הרצה חוזרת`) |
   | all four surfaces | visual order, clipboard sha256 against `fixtures/hebrew/`, caret, VoiceOver, Dynamic Type, dark mode, Hebrew keyboard | unverified (needs device) |

4. Fixture hashes: no fixture files were added. Bodies are built inside `crates/knobler-learn/tests/intel.rs`. The GPL upstream case wrote `report.json` whose sha256 the test printed as `0d4e2866f401dbccfa2996311f2a2698a22055d43981337d73a7750f6b36ca33`. The log file hash is in section 3.
5. Files added or changed
   - `Cargo.lock` — `knobler-learn` now lists `knobler-policy` (cargo wrote the one new line).
   - `crates/knobler-learn/Cargo.toml` — path dependency on `knobler-policy`.
   - `crates/knobler-learn/src/lib.rs` — publishes `intel`.
   - `crates/knobler-learn/src/main.rs` — offline `cycle` command over a scripted scenario.
   - `crates/knobler-learn/src/intel/mod.rs` — module tree and re-exports.
   - `crates/knobler-learn/src/intel/types.rs` — errors, ids, digests.
   - `crates/knobler-learn/src/intel/document.rs` — feed headers, SPDX allowlist, CVE/GHSA, registry JSON, arXiv title.
   - `crates/knobler-learn/src/intel/catalog.rs` — builtin pins for the upstream table plus CLI, terms, NVD, GHSA, two registries, and arXiv.
   - `crates/knobler-learn/src/intel/poll.rs` — conditional GET; 304 on a matching ETag; redirects are not followed.
   - `crates/knobler-learn/src/intel/filter.rs` — deterministic decision token before any summary.
   - `crates/knobler-learn/src/intel/replay.rs` — recorded-session replay injected by the caller.
   - `crates/knobler-learn/src/intel/reader.rs` — quarantined summary; capabilities stay empty; followed URL count stays 0.
   - `crates/knobler-learn/src/intel/evaluate.rs` — private git repository and detached worktree under the intel root.
   - `crates/knobler-learn/src/intel/brief.rs` — Hebrew evaluation text, weekly brief, ISO week.
   - `crates/knobler-learn/src/intel/state.rs` — `knobler-intel v1` state and content-addressed bodies.
   - `crates/knobler-learn/src/intel/engine.rs` — poll cycle, decision change, phone queue, CLI adopt.
   - `crates/knobler-learn/tests/intel.rs` — the acceptance tests.
   - `evidence/T90/CHECKPOINT.md`, `evidence/T90/REPORT.md`, `evidence/T90/cargo-test.log`.
6. Requests
   - Earlier in this task, letting cargo create `target/` inside the worktree returned `Operation not permitted (os error 1)`. `mktemp` under `/var/folders` did the same. The commands in section 3 used the task temp directory and passed.
   - `python3 scripts/plan.py scope T90` printed `0 files changed, 0 out of scope` because the branch has no commit yet. The working tree holds the files in section 5. `Cargo.lock` is a lockfile and is excluded from scope failures.
   - MEMORY: a task worktree cannot create `target/` or use `/var/folders`; set `CARGO_TARGET_DIR` and `TMPDIR` to `/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/<TASK>/`.
   - MEMORY: `HttpTransport` is HTTP/1.1 with no TLS crate. HTTPS pins are polled through an injected `Transport`. This task did not fetch live NVD or GitHub.
   - `knobler-store` `EntityType` was left unchanged. Intel state is files under the intel root. The reader test uses the existing taint journal.
7. Open risks and the next action
   - A caller that only has `HttpTransport` cannot poll the `https://` catalog URLs. The accept path was proven on `127.0.0.1` HTTP and on `ScriptedTransport`.
   - Adopting a CLI version changes the decision token and queues a second phone alert. That matches "alert only when a decision changes."
   - The evaluation commit hash includes the commit time, so `git rev-parse HEAD` differs between runs. The `report.json` digest for the fixed GPL fixture stayed `0d4e2866f401dbccfa2996311f2a2698a22055d43981337d73a7750f6b36ca33`.
   - Hebrew rendering on a Mac or iPhone is unverified (needs device).
   - Next action: supervisor review and submit from the main checkout. This session did not commit, merge, or push.
