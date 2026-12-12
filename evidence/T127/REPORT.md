# Report T127

**BLOCKED**: The macOS installed-run preflight fails with `sandbox-exec: sandbox_apply: Operation not permitted`. The lead must rerun the installed acceptance from a plain macOS shell that can apply the confinement profile, with Ollama serving the locally installed model. Neither build reached a live step during the installed replay.

- Branch `task-T127`, base `d218277410054fe8b510e5428f1b57bfea24b2e6`. Implementer Codex (GPT-6).
- Mac15,6, arm64, 18 GiB, macOS 27.2.1 (26B131), Rust 1.100.1, Cargo 1.100.1, Ollama 0.40.21, `qwen2.5-coder:7b` local model ID `dae161e27b0e`. Scratch tests used Apple Python 3.9.6. The shell's Python is 3.12.16.

## Acceptance

### Three exact goals, at least four passing integration commits in five runs each

The baseline plan allowed only `README.md`, `greeting.py`, and `test_greeting.py`. The old prompt demanded `test_greeting-added.py` as a fourth key. A candidate obeying the prompt failed the path check. Even a candidate that stayed in scope could never pass the requirement to add a previously nonexistent file. The validator would additionally require `Shalom` in a test for goal 3 and request updates to stale tests. Those checks were downstream of the path conflict. The original rehearsal did not retain the refused answers.

Commands and deciding output:

```text
$ python3 -B evidence/T127/model_replay.py --bin-dir /Users/owner/Developer/KNOBLER/target/debug --plans-only
selected model qwen2.5-coder:7b
✓ ollama — eligible
מבצע: ollama:qwen2.5-coder:7b
גבול כתיבה: README.md, greeting.py, test_greeting.py

$ python3 -B evidence/T127/model_replay.py --bin-dir crates/knoblerd/target/debug --repeat 5
stage confinement ...
BLOCKED confinement: this session cannot apply OS confinement, so the daemon refuses to run real steps (sandbox-exec: sandbox_apply: Operation not permitted); run the gate in a plain shell outside any sandbox
```

The fixed-build replay used the same `kn` client and the daemon produced by `cargo test`. It exited 2 before the first trial. The installed baseline replay had the same preflight result. The old prompt was then reproduced through Ollama's official CLI against the exact fixture and goals. The three replies each included the disallowed sibling test path. The updated prompt permits an existing test edit. The daemon now requires changed test contents for a test goal, retains the quoted-text check and stale-test guidance, and runs Python unittest discovery plus the whitespace check for this fixture.

```text
$ python3 -B evidence/T127/model_prompt_probe.py --prompt old
```

All three rows in [model_prompt_old_s1.jsonl](model_prompt_old_s1.jsonl) report `unapproved paths: ['test_greeting-added.py']`. Elapsed times were 5.2, 7.0, and 5.8 seconds.

```text
$ python3 -B evidence/T127/model_prompt_probe.py --prompt updated --repeat 5
$ python3 -B evidence/T127/model_prompt_probe.py --check-transcript evidence/T127/model_prompt_updated_15.jsonl
SCRATCH passes by goal: [4, 5, 5]
```

All 15 first replies passed the diagnostic answer-shape checks. The table reports Python test outcomes for the reviewed candidates in scratch. The installed integration outcome for every trial is unverified.

| Goal in rehearsal order | Trial 1 | Trial 2 | Trial 3 | Trial 4 | Trial 5 |
| --- | --- | --- | --- | --- | --- |
| 1. Change greeting and add a test in the named existing file | Pass | Pass | Fail | Pass | Pass |
| 2. Change greeting and update the assertion to Shalom, Dana! | Pass | Pass | Pass | Pass | Pass |
| 3. Card wording with quoted Hello and Shalom | Pass | Pass | Pass | Pass | Pass |

Trial 3 of goal 1 added a zero-argument call to the existing one-argument function. The decisive output was `TypeError: greeting() missing 1 required positional argument: 'name'`. See [the 15 answers](model_prompt_updated_15.jsonl) and [test output](model_scratch_unit.txt).

**Result**: Live installed commit acceptance unverified. The diagnostic model sample met the per-goal threshold. It provides no basis for replacing the selected 7B model.

### A daemon provider-stub test updates the existing test

```text
$ CARGO_TARGET_DIR="$PWD/crates/knoblerd/target" cargo test -p knoblerd
test rpc::tests::a_python_model_answer_can_update_the_existing_test_and_land ... ok
```

The stub supplies two existing files. The test verifies the landed diff contains exactly those files, checks both gate passes, and reruns the two unittests in a checkout of the integration branch.

**Result**: Pass.

### A refused answer is readable in step evidence

```text
$ CARGO_TARGET_DIR="$PWD/crates/knoblerd/target" cargo test -p knoblerd
test rpc::tests::an_unusable_model_answer_has_its_own_reason_and_runs_nothing ... ok
```

The test opens the exec root's `evidence/<step-key>-rejected-<nonce>.txt` file and checks the attempt numbers, validator explanation, readable response text, redaction of a synthetic token, and answer length limit. The file is created with mode 0600. Each record caps the answer at 8 KiB and the reason at 512 bytes after redaction. The exec log records the evidence filename. The refusal event and RPC presentation both explain in Hebrew what happened, that the project stayed unchanged, and where to check before retrying.

**Result**: Pass.

### REPORT carries the installed gate patch

```text
$ git apply --check evidence/T127/gate.patch
```

Exit 0 with empty output. A smoke run with a stubbed scenario and real Git and Python rejected a greeting-only commit and accepted the passing existing-test edit.

**Result**: Pass for the patch. Installed execution is unverified.

### Daemon suite

```text
$ CARGO_TARGET_DIR="$PWD/crates/knoblerd/target" cargo test -p knoblerd
```

**Result**: Pass. Exit 0, 101 passed, 5 ignored. The daemon binary test group printed `test result: ok. 40 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 4.78s`. See [cargo-test.log](cargo-test.log) for all test groups.

## Requirements and Hebrew audit

| Requirement | State and evidence |
| --- | --- |
| ORC-02 | Baseline proposals recorded the chosen local model and listed an eligible Ollama adapter. Daemon tests for eligible adapter choices, selected model receipts, and dispatch with the chosen adapter passed. See `model_baseline_plans.txt` and `cargo-test.log`. |
| REL-03 | This report links task/base, daemon components, regressions, and evidence. Independent review is pending. |
| CORE-07 | Provider-only diagnostics used the local Ollama service. A network-disabled installed run and its outbound connection check are unverified. |

| Surface | Checklist | Environment and result |
| --- | --- | --- |
| `step.failed` and RPC error | Plain Hebrew wording, source bytes and event round trip | macOS 27.2.1, daemon test passed for the exact presentation string. No injected values or directional formatting characters. |
| Client-rendered failure | Rendering, clipboard, search, caret and selection, keyboard, VoiceOver, Dynamic Type and contrast | Unverified on Mac and iPhone. No client changes are in scope. |

## Fixture SHA-256

| File | Diagnostic fixture SHA-256 |
| --- | --- |
| `greeting.py` | `70127f7dd36d23bbd9ed12d226d26fdc258c976030cf1cf5282adc13d35acbc7` |
| `test_greeting.py` | `2a477032bd21bc8b3f791df156d8d7bed7ec24c3f5ba49a70c310c6f5a22bd5e` |
| `README.md` | `a6708c4123939d345dd6dee39077e663f1cf4b6334c63a14abe0c984694410f9` |

## Files

- `crates/knoblerd/src/rpc.rs` permits approved existing test edits, reports validator failures, selects the Python gate, and adds regression coverage.
- `crates/knoblerd/src/exec.rs` writes the step-scoped refusal evidence.
- `evidence/T127/CHECKPOINT.md` records progress and the blocker.
- `evidence/T127/cargo-test.log` records the full daemon suite.
- `evidence/T127/gate.patch` is the lead's installed gate patch.
- `evidence/T127/model_baseline.txt` records the baseline confinement failure.
- `evidence/T127/model_baseline_plans.txt` records the selected model and approved paths.
- `evidence/T127/model_fixed_preflight.txt` records the fixed-build confinement failure.
- `evidence/T127/model_replay.py` runs the 15 installed replays on a host that supports confinement.
- `evidence/T127/model_prompt_probe.py` probes the local provider and verifies reviewed scratch candidates.
- `evidence/T127/model_prompt_old_s1.jsonl` records old-prompt answers.
- `evidence/T127/model_prompt_probe.jsonl` records the supplemental paired diagnostic.
- `evidence/T127/model_prompt_updated_15.jsonl` records all 15 updated-prompt answers.
- `evidence/T127/model_scratch_unit.txt` records Python test output for the reviewed answers.

## Requests

Lead to apply the exact patch below, or use `git apply evidence/T127/gate.patch`. It adds the Python fixture beside the existing Ollama scenario and checks the committed greeting and changed test on `knobler/integration`.

```diff
diff --git a/tests/installed/gate.py b/tests/installed/gate.py
--- a/tests/installed/gate.py
+++ b/tests/installed/gate.py
@@ -41,6 +41,7 @@
     'Change the greeting returned by src/greet.js from "Hello" to "Shalom". '
     "Keep the exported function name."
 )
+OLLAMA_CARD_GOAL = 'שנה את הברכה של הפרויקט מ-"Hello" ל-"Shalom" והוסף בדיקה לטקסט החדש'
 BIDI = re.compile("[⁦-⁩]")

 
@@ -483,7 +484,49 @@
                 self.fail(f"the model's change is not on the integration branch: {body!r}")

         self.scenario("ollama", "ollama-app", repo, OLLAMA_GOAL, "ollama", shalom)
+        self.ollama_card()
         self.notes.append(f"ollama: ran model {model}")
+
+    def ollama_card(self):
+        project = "ollama-card"
+        repo = self.make_project(
+            project,
+            {
+                "README.md": "# Greeting\n\nRun tests with python3 -m unittest discover.\n",
+                "greeting.py": 'def greeting(name):\n    return f"Hello, {name}!"\n',
+                "test_greeting.py": (
+                    "import unittest\n\n"
+                    "from greeting import greeting\n\n\n"
+                    "class GreetingTest(unittest.TestCase):\n"
+                    "    def test_greeting(self):\n"
+                    '        self.assertEqual(greeting("Dana"), "Hello, Dana!")\n'
+                ),
+            },
+        )
+
+        def check_card(repo_dir, tip):
+            tests = self.git(repo_dir, "diff", "--name-only", "--diff-filter=AM", "main",
+                             tip, "--", ":(glob)**/test*.py")
+            if not tests:
+                self.fail("the integration commit does not add or update a Python test")
+            with tempfile.TemporaryDirectory(dir=self.base) as checkout:
+                self.git(checkout, "clone", "--quiet", "--single-branch",
+                         "--branch", "knobler/integration", repo_dir, ".")
+                greeting = self.run(
+                    [
+                        "python3", "-B", "-c",
+                        'from greeting import greeting; '
+                        'assert greeting("Dana") == "Shalom, Dana!"',
+                    ],
+                    cwd=checkout,
+                )
+                if greeting.returncode:
+                    self.fail(f"unexpected greeting in the integration commit: {greeting.stderr.strip()}")
+                suite = self.run(["python3", "-B", "-m", "unittest", "discover"], cwd=checkout)
+                if suite.returncode or not re.search(r"Ran [1-9][0-9]* tests? in", suite.stderr):
+                    self.fail(f"integration tests did not pass: {suite.stdout}{suite.stderr}")
+
+        self.scenario("ollama-card", project, repo, OLLAMA_CARD_GOAL, "ollama", check_card)

     def network(self):
         """CORE-07 sample: the daemon holds no outbound connection and listens only where
```

## Remaining verification

Run the 15 installed replays and the CORE-07 network-disabled check from a shell where the macOS confinement preflight succeeds. Obtain an independent review after that run.
