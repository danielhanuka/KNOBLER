# Review T68 — Grok 4.7 (implementer: claude:sonnet)

Rebuilt from branch `task-T68` at `d38bbd2e3671335f5668bf9b9eb4e82095609a5c` (attempt 2 is `d427912`). Machine: Apple M3 Pro, macOS 27.2.1, rustc 1.100.1, cargo 1.100.1. `CARGO_TARGET_DIR=/tmp/knobler-T68-review-target`. Supervisor `evidence/T68/CHECKS.txt` says `CHECKS: PASS` (`sh scripts/ci.sh --fast`, exit 0). This review did not re-run `ci.sh`.

## 1. Rebuild

```text
cargo test -p knobler-policy --test redact_acceptance -- --nocapture --test-threads=8
Finished `test` profile [unoptimized + debuginfo] target(s) in 5.95s
running 6 tests
test binary_attachment_redaction_preserves_non_utf8_and_removes_secrets ... ok
test cannot_be_disabled_by_model_skill_or_imported_text ... ok
test redaction_is_deterministic_idempotent_and_handles_adjacent_secrets ... ok
test real_project_corpus_false_positive_rate_reported ... ok
test one_megabyte_scan_meets_p37_performance_target ... ok
test seeded_secrets_corpus_zero_leaks_in_sim_provider_logs_and_export ... ok
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.67s
```

T09 suite, same rebuild: `cargo test -p knobler-policy --test acceptance` → `test result: ok. 8 passed; 0 failed` in 0.77s. Crate unit tests: `running 0 tests` (the guard is covered by `redact_acceptance`).

## 2. Accept clauses

### Seeded secrets corpus: zero leaks in captured sim-provider payloads, logs and an export

Command: the debug `redact_acceptance` run above.

```text
test seeded_secrets_corpus_zero_leaks_in_sim_provider_logs_and_export ... ok
```

Result: pass. The test drives `GuardedSimProvider` around `SimProvider`, refuses capture on Ask, then sends only the redacted turn, and asserts the seeded needles are absent from captured specs, captured turns, the audit journal, redacted logs, the redacted evidence file, and the restored export.

### False-positive rate on a real-project corpus is reported

Same command. Verbatim:

```text
real-project corpus: files=110 lines=15505 bytes=637302 files_with_fp=1 findings=1 fp_rate_files=0.9091% fp_per_1k_lines=0.0645
  fp: crates/knobler-store/src/tests.rs:369 [openai-key]   const SECRET: &str = "[REDACTED:openai-key]";     const TITLE: &str
test real_project_corpus_false_positive_rate_reported ... ok
```

Result: pass. The rate is reported. The single hit is the OpenAI-shaped fixture in `crates/knobler-store/src/tests.rs:369`. The scanner's preview replaces it with `[REDACTED:openai-key]`. The test's own ceiling (≤ 1% of files and ≤ 0.5 per 1k lines) holds: 0.9091% and 0.0645.

### Scanning 1 MB stays within `docs/PERFORMANCE_TARGETS.md` (P37 median ≤ 20 ms)

Debug, same run (the test asserts ≤ 100 ms here and does not apply the 20 ms gate):

```text
P37 1 MiB secret egress scan (debug): samples_ms=[20.23, 20.49, 20.62] median_ms=20.49 max_ms=20.62 target_ms=20.00 findings=5
test one_megabyte_scan_meets_p37_performance_target ... ok
```

Release, measured by me:

```text
cargo test --release -p knobler-policy --test redact_acceptance one_megabyte_scan_meets_p37_performance_target -- --nocapture --test-threads=1
P37 1 MiB secret egress scan (release): samples_ms=[2.18, 2.20, 2.36] median_ms=2.20 max_ms=2.36 target_ms=20.00 findings=5
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.01s
```

Result: pass. Release median 2.20 ms is within P37 (≤ 20 ms). The slowest of the three samples is 2.36 ms, within 2× the measured median (4.40 ms) and within 2× the 20 ms target. All 5 embedded secrets were found. The debug median, 20.49 ms, is outside the 20 ms figure; P37 is applied to the optimized build.

## 3. Scope

```text
python3 scripts/plan.py scope T68
12 files changed, 0 out of scope
```

Result: pass. Files: `Cargo.lock`, `crates/knobler-policy/Cargo.toml`, `crates/knobler-policy/src/lib.rs`, `crates/knobler-policy/src/redact/{env,exact,mod,patterns}.rs`, `crates/knobler-policy/tests/redact_acceptance.rs`, and `evidence/T68/{CHECKPOINT,CHECKS,REPORT,test-output}.md/.txt`.

## 4. Adversarial probe

A separate binary under `/tmp/t68-probe` (not in the tree) linked `knobler-policy` and called `check_outbound_str`, `check_provider_turn`, `check_session_spec`, `redact_log_line`, and `redact_evidence_str` with synthetic values. Output labels only; no secret bytes were printed.

Held (Ask, redacted preview does not contain the secret, or in-place redaction removes it):

- Private keys: PKCS#8, PKCS#1 with CRLF, OpenSSH, PGP, truncated EC PEM with real newlines, JSON-escaped PEM that still contains an END line, PuTTY v3 block that contains `Private-MAC:`.
- Known tokens: OpenAI `sk-proj-`, Anthropic `sk-ant-`, GitHub `ghp_`, GitLab `glpat-`, AWS access key id, Google API key, Slack `xoxb-`, Stripe `sk_live_`, JWT, age, npm, Hugging Face.
- AWS secret access key on the same line as `aws_secret_access_key=`.
- URL userinfo password inside a `postgresql://` grant on a `SessionSpec`.
- `Authorization: Bearer` with a normal space.
- A `# nosecret` line above a GitHub token (the guard still Asks).
- Loaded `.env` values, including a quoted token, an 8-character password, and a low-entropy registered value.
- Keychain values: verbatim, verbatim with reserved characters, uppercase percent-encoding, standard base64, padded base64.
- Same-line `api_key = "..."` high-entropy value.
- GitHub token only in context-pack provenance.
- Log line and evidence string redaction, idempotent second pass, adjacent-token previews, binary attachment Ask, clean English sentence Allow.
- The attempt-2 fix: the bare prefix `PuTTY-User-Key-File-` is Allow (0 redactions).

Misses, reproduced by that probe:

- Lowercase percent-encoding of a Keychain value that contains `/` (`%2f` where the registered form has `%2F`) is Allow.
- Base64 of a Keychain value with newlines inserted every 16 characters is Allow. The contiguous and padded forms are Ask.
- `api_key:` with the value on the next line, and pretty-printed JSON with a newline between the key and the value, are Allow. The same value on one line is Ask.
- `Authorization: Bearer` followed by a tab, and `bEARER`, are Allow. `Bearer`, `bearer`, and `BEARER` are covered by the prefix bitset.
- A PuTTY block without `Private-MAC:` returns Ask, and the private-line body is still in the redacted preview.
- A truncated PEM whose lines are separated by the two characters `\` and `n`, with no END line, returns Ask, and the key body is still in the redacted preview.
- A Slack webhook URL is Allow. Slack `xoxb-` tokens are Ask.
- `password=` plus a 10-character mixed password is Allow (high-entropy minimum length is 12) unless that exact value was loaded from `.env` or the Keychain.
- A zero-width space inside a GitHub token is Allow.

## 5. Defects

None of the misses fail the seeded-corpus clause, the reported false-positive rate, or the release P37 measurement. Ordinary forms of all five detector families Ask, and the redacted preview does not contain the secret.

- `crates/knobler-policy/src/redact/patterns.rs:582-586` — `match_putty_private_key` without `Private-MAC:` returns the end of the header line only. Reproduce: outbound text starting `PuTTY-User-Key-File-2: ssh-rsa` plus a `Private-Lines:` body and no `Private-MAC:` line. Decision is Ask, and the body remains in `redacted_preview`. A block that includes `Private-MAC:` is fully redacted.
- `crates/knobler-policy/src/redact/patterns.rs:524-561` — truncated PEM redaction requires real PEM lines. A truncated block whose body is separated by a backslash and `n`, with no END line, redacts the header only, so the body stays in the preview. The same truncated block with real newlines is fully redacted, and a JSON-escaped block that still contains the END line is fully redacted.
- `crates/knobler-policy/src/redact/env.rs:588-602` and `crates/knobler-policy/src/redact/mod.rs:367-390` — Keychain percent-encoding is registered with uppercase hex only. A value containing `/`, percent-encoded with lowercase hex, is Allow on `check_outbound_str`. The uppercase encoding of the same value is Ask.
- `crates/knobler-policy/src/redact/patterns.rs:433-468` — credential assignment does not read past a newline, so a high-entropy value on the line after `api_key:` is Allow.
- `crates/knobler-policy/src/redact/patterns.rs:52-58` and `698-706` — Bearer detection is gated by the pairs `Be` / `be` / `BE` and a literal space. `bEARER` and a tab after `Bearer` are Allow.
- `crates/knobler-policy/src/redact/exact.rs:98-106` — Keychain base64 must be contiguous. Newlines inside the encoding are Allow.
- `crates/knobler-policy/src/redact/patterns.rs:773` — high-entropy values shorter than 12 bytes are ignored. An unregistered 10-character password assignment is Allow.
- `crates/knobler-policy/src/redact/mod.rs:1077-1088` — the Hebrew Ask summary uses the plural "סודות" for every count, including 1. The sentence does say what was detected, that the content stayed local, and that the owner should approve a redacted send or cancel. Rendered bidi, caret, and VoiceOver checks are unverified: this crate has no rendered surface.

`scripts/ci.sh --fast` was not re-run here. Supervisor result in `evidence/T68/CHECKS.txt`: `CHECKS: PASS`.

VERDICT: PASS
