# Report T64

## 1. Task, branch, base, tool and model

- Task: **T64 / AUT-03** — integration state model and first activated integrations.
- Branch: `task-T64`.
- Original base revision: `31beb3d5908d647049baae8935a65df34b6d755e`; attempt 5 resumed at `1676eb9c0a9408dcfebb849c31e1b1d675cf58d6` after the prior review returned FAIL for the filesystem TOCTOU defect.
- Tool/model: OpenCode, provider `opencode-go`, **Kimi K3.1 Pro** (`kimi-k3.1-pro`).
- Attempt 5 preserves the completed state model and MCP connector. It fixes the reviewed filesystem race and adds deterministic regressions.
- No commit, merge, push, ledger edit, generated-file edit, purchase or credential operation was made.

## 2. Environment actually used

- Hardware architecture: `arm64`.
- OS: macOS `27.2.1`.
- Runtime: `Python 3.12.16`.
- Implementation dependencies: Python standard library only. MCP acceptance uses the existing independent T63 Python fixture peer; no network service, account, credential or paid operation was used.

## 3. Acceptance

### Accept clause

> each shows configured, authenticated, last probe, tested operations and current failure, with one permitted operation and one failure path in evidence.

### Exact command

```bash
set -o pipefail; TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T64/opencode python3 integrations/connectors/verify.py 2>&1 | tee evidence/T64/acceptance.txt
```

### Output

The full verbatim output, including both complete freshly reloaded JSON states, is in `evidence/T64/acceptance.txt`. Its deciding final line is:

```text
PASS: AUT-03 — 2/2 activated integrations expose configured, authenticated, last probe, tested operations and current failure; each has one permitted operation and one failure path.
```

The persisted state records show:

- `filesystem-local`: `configured: true`, `authenticated: true`, `auth_status: not_required`, successful `last_probe`, permitted/succeeded `read_text` of `hello.txt` (19 UTF-8 bytes), then permitted/failed `read_text` of `missing.txt`; `current_failure.code` is `not_found`.
- `mcp-fixture`: `configured: true`, `authenticated: true`, `auth_status: not_required`, successful pinned-protocol `last_probe`, permitted/succeeded `call_tool` for `fixture.echo`, then permitted/failed `call_tool` for allowlisted nonexistent `fixture.absent`; `current_failure.code` is `mcp_remote_error` and the recorded peer error is `-32602`.

For both integrations, `verify.py` asserts every required display field, a successful probe, at least one permitted successful operation, at least one recorded failure, and a non-null current failure after reloading state from disk. `authenticated: true` / `auth_status: not_required` means these local no-credential transports are auth-ready; it does not claim an external login.

**Result: pass.**

### Supporting regression suite

Exact command:

```bash
set -o pipefail; TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T64/opencode python3 -m unittest discover -s integrations/connectors/tests -v 2>&1 | tee evidence/T64/unit-tests.txt
```

Deciding output (full verbatim output in `evidence/T64/unit-tests.txt`):

```text
Ran 17 tests in 0.266s

OK
```

The suite covers both integrations' success/failure state paths, disk reload, CLI configure/execute/show, failure clearing with retained history, failed probes, path confinement, MCP taint/provenance, allowlist and protocol enforcement, timeout/invalid transport handling, model validation, and the reviewed filesystem races.

Attempt 5 adds:

- `test_filesystem_symlink_swap_at_open_cannot_escape_root`: replaces the checked leaf with an outside-root symlink immediately before the real `os.open`; the operation is denied with `path_outside_root`, and `EXTERNAL SECRET` is absent from the result.
- `test_filesystem_root_replacement_cannot_redirect_next_execution`: replaces the configured root with an outside-root symlink before the next service execution; the read fails and outside content is not returned.

The supplemental descriptor-race probe in `evidence/T64/fix-adversarial.txt` reports:

```text
LEAF SWAP PASS: denied with path_outside_root; outside content not read
DIRECTORY SWAP PASS: contained with not_a_file; outside content not read
```

The original review probe, rerun in `fix-review-adversarial.txt`, reports `ADVERSARIAL PASS` with `swap triggered=False`: normal reads no longer call its patched `Path.resolve`. The deterministic `os.open` regression above performs the actual swap and is the deciding regression for the reported defect.

### Fast CI and scope

Exact command:

```bash
set -o pipefail; TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T64/opencode sh scripts/ci.sh --fast 2>&1 | tee evidence/T64/ci-fast.txt
```

Deciding output:

```text
ci: ok   cargo test (56s)
ci: ok   web build (0s)
ci: ok   web test (1s)
ci: ok   plan validate (0s)
ci: PASS in 57s (--fast)
```

Scope and whitespace checks:

```bash
python3 scripts/plan.py scope T64
git diff --check
```

Output/result:

```text
19 files changed, 0 out of scope
```

`git diff --check` produced no output and exited 0.

## 4. Fixture hashes (SHA-256)

- Existing T63 MCP peer `integrations/mcp/fixture_peer_server.py`: `fbbe7f7f771043bf5001a07bcf83781efb3e3c57c4d4b3b2c49e3c6fbf920536`.
- Runtime filesystem UTF-8 content `שלום, KNOBLER!\n` (generated inside the temporary test directory): `cc6f25d06ad244157cf7097a738c07bc9ee38c8a606d2f767906b082c2e4d918`.
- Runtime MCP echo content `connector-ok`: `cab735fe132f4be71ede720fefe954e4d76e27634f5e9718595bab21ac9a1166`.

## 5. Files added or changed

Implementation for the complete task:

- `integrations/connectors/README.md` — state contract, authentication semantics, CLI, process lifetime, security boundaries and verification instructions; attempt 5 documents no-follow descriptor traversal.
- `integrations/connectors/cli.py` — development CLI for configuration, probe, execution and public-state display.
- `integrations/connectors/verify.py` — executable two-integration AUT-03 acceptance check with persisted-state output.
- `integrations/connectors/knobler_connectors/__init__.py` — public package exports.
- `integrations/connectors/knobler_connectors/model.py` — validated integration/probe/operation/failure state model and transitions.
- `integrations/connectors/knobler_connectors/store.py` — validated JSON loading, atomic unique-temporary-file writes and mode-0600 state files.
- `integrations/connectors/knobler_connectors/service.py` — connector configuration and shared probe/operation state handling.
- `integrations/connectors/knobler_connectors/filesystem.py` — root-confined, regular-file-only, bounded UTF-8 reads using descriptor-relative no-follow traversal and same-descriptor `fstat`/`read`.
- `integrations/connectors/knobler_connectors/mcp.py` — pinned MCP stdio discovery/list/call connector, tool allowlist, bounded process group and tainted results.
- `integrations/connectors/tests/test_connectors.py` — 17-test standard-library regression suite, including open-time leaf-swap and next-execution root-replacement regressions.

Attempt 5 evidence:

- `evidence/T64/CHECKPOINT.md` — resumable checkpoint updated after the acceptance clause and final checks.
- `evidence/T64/acceptance.txt` — full final AUT-03 output and both public states.
- `evidence/T64/unit-tests.txt` — full final 17-test output.
- `evidence/T64/ci-fast.txt` — full final fast-CI output.
- `evidence/T64/fix-adversarial.txt` — actual leaf/intermediate-directory swap results.
- `evidence/T64/fix-review-adversarial.txt` — rerun of the prior review's original probe, including its `swap triggered=False` detail.
- `evidence/T64/REPORT.md` — this report.

No file outside the task's assigned paths was changed.

## 6. Requests

- None. No contract change, additional path, credential, dependency, purchase or sandbox exception is needed.
- Attempt 5 caused no `Operation not permitted` event. The prior review recorded one for supplemental `py_compile` cache creation; it was not repeated and no workaround was attempted.

## 7. Open risks and the next action

- Filesystem reads intentionally reject every symlink, including a symlink whose target remains inside the configured root. This fail-closed behavior prevents path-replacement races and is documented.
- The activated implementations remain local and no-credential. Future OAuth/network connectors must add Keychain-backed authentication and map real authentication failures into the supplied state model; this task does not claim those external integrations are active.
- The store prevents partial files through atomic replacement but is not a multi-writer transaction log. A daemon embedding this package should serialize read-modify-write operations per integration until cross-process locking is added.
- MCP command activation is trusted setup. Runtime calls remain constrained by the tool allowlist; command strings never pass through a shell, and no peer process is retained between operations.
- No known AUT-03 acceptance blocker remains. The prior filesystem TOCTOU defect is covered by deterministic open-time and root-replacement regressions.

Next action: an independent reviewer should rerun the acceptance command, all 17 tests, the race regressions and scope check, then replace the prior FAIL verdict through the normal review process. The supervisor commits and merges only after PASS.
