# Live ledger (two real, tiny tasks)

Used only by `python3 scripts/devloop.py selftest --live`: the supervisor drives real agent sessions, on whichever executors are usable, through the full path (brief, sandbox, checks, review on another model, sync, merge) in a throwaway repository. It spends a few small sessions of the owner's existing plans (D-01) and nothing else. S02 builds on what S01 merged, so the second agent starts from the first one's result with no shared session.

## Phase 0 — live run

- [ ] S01 (start) runtime | REQ: DEV-07 | paths: crates/knobler-engine/** — Create `crates/knobler-engine/visible_len.py` with a function `visible_len(text)` that returns the number of characters in `text`, not counting Hebrew points and cantillation marks (U+0591–U+05C7). Run as a script it asserts `visible_len("שָׁלוֹם") == 4` and `visible_len("abc") == 3`, then prints `ok`. Accept: the script prints `ok` and exits 0. Check: `python3 crates/knobler-engine/visible_len.py`
- [ ] S02 (S01) qa | REQ: DEV-06 | paths: tests/** — Create `tests/test_visible_len.py`: it adds `crates/knobler-engine` to `sys.path`, imports `visible_len` from the module merged by S01, asserts three further cases (empty string, Latin only, Hebrew mixed with Latin and digits) and prints `ok`. Accept: the script prints `ok` and exits 0. Check: `python3 tests/test_visible_len.py`
