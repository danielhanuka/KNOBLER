# Lead plain-shell runs — 10 Dec 2026 (Ollama 0.40.21 serving, `qwen2.5-coder:1.5b`)

- `python3 tests/installed/faults.py --clean-bin-dir target/debug` → all three `detected` (adapter-lookup, execution → `sim:approve`, lan-flag → `lan`). Clause 2 holds.
- `python3 tests/installed/gate.py --bin-dir target/debug`: every `sim:*` stage ok, `ollama:select … ollama:run` ok, then **5 of 5 runs**: `GATE FAILED stage=ollama:commit: the integration branch has the same files as main: no change landed`.

The failure is a defect in gate.py, not in the build. With `--keep`, `ollama-app` has `land S1` on `knobler/integration`, and `git diff --stat main knobler/integration` shows `src/greet.js | 3 +--`; the file now returns `"Shalom"`. gate.py:372–374 compares the lists of file **names** (`ls-tree -r --name-only`). A change that edits an existing file and adds none looks like "no change". The sim scenario passes only because it adds `work/S1/x/S1.txt`.

Fix:
- Compare content: `git diff --quiet main knobler/integration` must report a difference, or compare the two tree ids.
- For the ollama scenario also assert that the goal's text is in the landed file.
- Add a self-check for the case "an existing file was edited and none was added".

Also take review defect 1: wrap each stage so an unexpected exception still prints `GATE FAILED stage=<name>`.

After this merges, the lead wires the flag in `scripts/ci.sh` and records the plain-shell run (clause c).

## Lead plain-shell runs after attempt 2 — 10 Dec 2026
- `python3 tests/installed/gate.py --bin-dir target/debug` → `GATE PASSED` 3 of 3 (sim and ollama scenarios, `qwen2.5-coder:1.5b`).
- `python3 tests/installed/faults.py --clean-bin-dir target/debug` → 3 `detected`.

Clauses 1 and 2 hold on the host. Clause c: the lead wires `--installed` into `scripts/ci.sh` on main right after this merge; the run is recorded in the lead log.
