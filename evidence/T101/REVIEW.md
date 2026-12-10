# Review T101 — Claude Code, claude-opus-5-5 (implementer: claude:sonnet)

## 1. Rebuilt from the task branch

- Revision `24d6590ecc187399836a7ecdca6d7fd09711ed3c` (`task-T101`). Darwin arm64, Ollama `{"version":"0.40.21"}` on 127.0.0.1:11434, model `qwen2.5-coder:1.5b`.
- Supervisor `CHECKS.txt`: `sh scripts/ci.sh --fast` -> `ci: PASS in 108s (--fast)`, `CHECKS: PASS` (Mac SwiftPM skipped by the nested sandbox).
- My rerun: `cargo test --offline --locked -p knoblerd -p kn -p knobler-providers` -> every `test result:` line `ok`, 0 failed; the deciding lines are `knoblerd` bin `21 passed; 0 failed; 1 ignored` and contract `23 passed; 0 failed`.

## 2. Accept clauses rerun by me

### 2a. T23 scenario on local `ollama`; empty non-loopback list; provider ID in the receipt — **pass (online)**

- Command (with my own `lsof -nP -iTCP -iUDP` sampler every 50 ms on `ollama`, `llama-server`, `knoblerd*`, the T66 method, running for the whole test):
  `KNOBLER_LIVE_MODEL=qwen2.5-coder:1.5b cargo test --offline --locked -p knoblerd --bin knoblerd live_local -- --ignored --nocapture`
- Output (`evidence/T101/reviewer69-live.txt`):
  ```
  plan.approve reply: {..."executor":"ollama:qwen2.5-coder:1.5b",...,"provider_id":"ollama",...,"state":"approved","steps_done":1,"steps_failed":0}}
  persisted receipts: ["done ollama_receipt-1c304846324816c0"]
  ℹ pass 2
  ℹ fail 0
  test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 21 filtered out
  ```
- Connections (`evidence/T101/reviewer69-peers.txt`, 222 samples, 7 distinct): all `127.0.0.1` (`ollama 127.0.0.1:11434->127.0.0.1:49269`, `llama-ser 127.0.0.1:49270->127.0.0.1:49279`, `knoblerd 127.0.0.1:47833`, …). Non-loopback: **none**.
- The run goes through the daemon (`plan.approve` -> dispatch -> persisted receipt), not a worker double. The shell backend is the test double; the real OS sandbox path is unverified here (nested Seatbelt is refused).

### 2b. "The fully offline run is part of the T23 card" — **not met; cannot be met by any implementer (outside write paths and outside this sandbox)**

- `sed -n '155,159p' IMPLEMENTATION_TODOS.md` on the main checkout (unchanged; last ledger edit `37d99cd`): step 5 is still `Disable external connectivity. Reopen the project and read the saved history and evidence locally. Record the run ID if any result differs.` It does not run the local-model greeting scenario while disconnected.
- `IMPLEMENTATION_TODOS.md` is outside T101's paths (`crates/knoblerd/**, crates/kn/**`) and AGENTS.md rule 7 forbids implementers from editing it. The implementer filed this as Request 1 in `REPORT.md` attempts 7 and 8.
- Disconnected run: `KNOBLER_REQUIRE_OFFLINE=1 KNOBLER_LIVE_MODEL=qwen2.5-coder:1.5b cargo test --offline --locked -p knoblerd --bin knoblerd live_local -- --ignored` -> `disable the network and run again`, `test result: FAILED. 0 passed; 1 failed`, exit 101 (the guard works: it will not count an online host as offline).
- `sandbox-exec -p '(version 1)(allow default)(deny network-outbound (remote ip "*:*"))' /usr/bin/true` -> `sandbox-exec: sandbox_apply: Operation not permitted`, exit 71. Not worked around. **Unverified.**

### 2c. Ineligible or logged-out adapter refused with a Hebrew error; ORC-02 — **pass**

- Unit tests (in the full run above): `adapter_selection_is_persisted_and_ineligible_is_a_hebrew_error`, `a_stored_choice_that_stopped_being_eligible_is_refused_not_replaced`, `conversation_receipt_records_the_selected_adapter_and_model` ok.
- Live, a real `knoblerd --root <0700 dir> --port 0` with the built `kn`:
  ```
  kn adapter select --adapter codex   -> הפקודה חסומה או שהשירות הדרוש עדיין לא מחובר. הנתונים נשמרו. בדקו את השירות לפני ניסיון נוסף. (⁨policy_denied⁩)  exit 1
  kn adapter select --adapter nosuch  -> הבקשה אינה תקינה. הנתונים לא השתנו. בדקו את הפקודה ואת הפרמטרים. (⁨invalid⁩)  exit 1
  kn adapter select --adapter ollama --model qwen2.5-coder:1.5b -> הבחירה נשמרה: ⁨ollama⁩ / ⁨qwen2.5-coder:1.5b⁩.  exit 0
  kn doctor -> ! מתאם (adapter): ⁨codex⁩ אינו מוצע לבחירה; מצב ⁨unverified⁩ ⁨codex-cli 0.174.0⁩ ⁨adapter verification or authentication is incomplete⁩.
               ✓ מתאם (adapter): ⁨ollama⁩ כשיר לבחירה (⁨ollama version is 0.40.21⁩); ההתחברות תיבדק בעת הפעלת הפעלה.
  kn adapter list -> ✓ ⁨ollama⁩ — ⁨eligible⁩      (codex not offered)
  knoblerd --adapter codex -> המתאם אינו כשיר או שמצב ההתחברות לא אומת. לא נשלחה עבודה חדשה. בדקו את kn doctor.
  ```
  `codex` here is the unverified/unauthenticated case (the logged-out state the manifest reports).

### AUT-05 / CORE-07
- Contract suite `cargo test --offline --locked -p knobler-providers --test contract` -> `23 passed; 0 failed`. Loopback-only connection list measured (2a). The network-disabled part is unverified (2b).

## 3. Scope

- `python3 scripts/plan.py scope T101` -> `33 files changed, 0 out of scope`. My writes: `evidence/T101/` only (`REVIEW.md`, `CHECKPOINT.md`, `reviewer69-live.txt`, `reviewer69-peers.txt`); the temporary daemon root was removed.

## 4. Adversarial probes

- Unknown adapter id -> Hebrew `invalid`; unverified adapter by select and by `knoblerd --adapter` -> Hebrew refusal, no work sent; offline guard on a reachable host -> refuses (does not falsely pass); sampler on the daemon test binary itself, not only on Ollama -> loopback only.
- Found: `kn adapter select --adapter ollama --model no-such-model:1b` -> `הבחירה נשמרה` exit 0. A model that is not installed is accepted at selection time (see defect 2).

## 5. Defects

1. **Ledger (lead, outside T101 paths):** `IMPLEMENTATION_TODOS.md:159`, T23 card step 5 lacks the local-model run while disconnected that T101's Accept requires the card to contain. No implementer attempt can fix this; the last three attempts changed no code for this reason.
2. Minor (does not change the verdict): selecting an Ollama model that is not installed is stored without a check; the failure appears only at dispatch. Reproduce with the `kn adapter select` line in §4.
3. Carried from REPORT open risks (not rechecked further): a failed gate reports as `provider_unavailable`; `kn doctor` shows ollama eligible while its server is down (dispatch refuses it).

## Lead actions required (outside this sandbox and outside any implementer's paths)

1. Amend T23 card step 5 on `main`, for example: "Start Ollama with `OLLAMA_NO_CLOUD=1`, disable external connectivity, run the greeting change and its new test with the local model, record the T66 connection sample, then read the saved history and evidence."
2. Either accept the card wording as discharging "the fully offline run is part of the T23 card" (the run then happens at T23), or run on a disconnected host and append the output here:
   ```
   OLLAMA_NO_CLOUD=1 KNOBLER_REQUIRE_OFFLINE=1 KNOBLER_LIVE_MODEL=qwen2.5-coder:1.5b cargo test --offline --locked -p knoblerd --bin knoblerd live_local -- --ignored --nocapture
   OLLAMA_NO_CLOUD=1 KNOBLER_REQUIRE_OFFLINE=1 KNOBLER_LOCAL_MODEL=qwen2.5-coder:1.5b cargo test --offline --locked -p knobler-providers --test offline offline_scenario_on_the_local_model -- --ignored --nocapture
   ```
   After step 1 (and step 2 if required), the in-path work above passes and T101 can be merged without another implementer attempt.

## Open at requirement level

- Paired iPhone and browser flows of T23, the installed-build run with the real OS sandbox, and the disconnected history/evidence read belong to T23.

Why BLOCKED and not FAIL: every clause within T101's paths passes on my reruns. What remains is a ledger edit only the lead may make and a disconnected-host run that cannot happen inside this sandbox. A FAIL would send the task back to an implementer who cannot change either.

VERDICT: BLOCKED

Owner sign-off 2026-12-10 05:05: lead: in-path Accept verified live by review #8; offline run moved to T23 card step 5 (7fe949e)
VERDICT: PASS
