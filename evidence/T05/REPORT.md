# Report T05

Branch `task-T05`, base `10162667236a9835287fe6f4c0d219cfd97f576d`, attempt 1, Codex GPT-6. Apple Silicon arm64, macOS 27.2.1 (26B131), Python 3.12.16.

## Acceptance

### Every document named in the plan exists

```sh
python3 - <<'PY'
from pathlib import Path
paths = [f"docs/{name}.md" for name in (
    "VISION REQUIREMENTS ARCHITECTURE RESEARCH_SYNTHESIS MIGRATION_AUDIT PROGRESS "
    "DECISIONS VERIFICATION_REPORT BENCHMARK_RESULTS THIRD_PARTY_NOTICES "
    "USER_GUIDE_HE LEARNING_SYSTEM RECOVERY CONTRACTS HEBREW_UX PARALLEL_EXECUTION"
).split()] + ["KNOBLER-3-PLAN.md", "IMPLEMENTATION_TODOS.md", "tasks/agents.json"]
for name in paths:
    assert Path(name).is_file() and Path(name).stat().st_size, name
    print(name)
print(f"{len(paths)} plan document paths present and nonempty")
PY
```

Verbatim deciding line:

```text
19 plan document paths present and nonempty
```

Result: **pass**. For REL-05's tagged-revision criterion, `git tag --points-at HEAD` had empty output. Tagged-release agreement is **unverified** pending T22.

### Every pinned dependency resolves tag → commit → digest

```sh
git ls-remote https://github.com/yonaskolb/XcodeGen.git 'refs/tags/2.46.0*'
set -o pipefail
curl -fsSL https://github.com/yonaskolb/XcodeGen/releases/download/2.46.0/xcodegen.zip | shasum -a 256
shasum -a 256 docs/licenses/XcodeGen-2.46.0.txt
python3 scripts/license_check.py --sbom
python3 scripts/license_check.py
```

```text
8445e778451c7e44237b90281bde622d764b0084	refs/tags/2.46.0
4d9e34b62172d645eed6457cac13fc222569974098ef4ee9c3368bedf0196806  -
1e210fcab168d549f41a7495d11a7092836bc38c742baa5e21c0883cd0f1d1a1  docs/licenses/XcodeGen-2.46.0.txt
{
  "components": []
}
license check: ok (allowlist and SBOM notices match)
```

Result: **pass**. XcodeGen is the pinned initial development dependency. The XcodeGen notice was fetched from the upstream commit. The Cargo/npm inventory is empty. Inspection of `apps/KnoblerKit/Package.swift` found only first-party targets with no external Swift packages.

### REL-03 — Every requirement shows its state and evidence path

```sh
python3 -B - <<'PY'
import sys
from pathlib import Path
sys.path.insert(0, "scripts")
import plan
tasks, bad = plan.load_tasks()
rows = [tuple(cell.strip() for cell in row.strip("|").split("|"))
        for row in Path("docs/TRACEABILITY.md").read_text().splitlines()[4:]]
assert not bad
assert len(rows) == len(plan.load_reqs())
assert {row[0] for row in rows} == set(plan.load_reqs())
for requirement, task_ids, state in rows:
    mapped = [task for task in tasks.values() if requirement in task["reqs"]]
    assert task_ids.split(", ") == [task["id"] for task in mapped], requirement
    assert state == f"{sum(task['done'] for task in mapped)}/{len(mapped)}", requirement
    assert all(Path("evidence", task["id"]).parent == Path("evidence") for task in mapped)
print(f"{len(rows)} requirements match ledger state and map to evidence/<task ID>/")
PY
```

```text
103 requirements match ledger state and map to evidence/<task ID>/
```

Result: **pass** for the mapping. The verification report explains how to follow evidence paths and interpret missing records at the same revision.

### HEB-04 — USER_GUIDE_HE and quick start reviewed by the owner

```sh
python3 - <<'PY'
from pathlib import Path
import re
guide = Path("docs/USER_GUIDE_HE.md").read_text()
assert '<div dir="rtl" lang="he">' in guide
assert '<h2>התחלה מהירה</h2>' in guide
assert guide.count("<li>") == guide.count("</li>") == 4
for value in ("Mac", "iPhone", "0 USD"):
    assert not re.search(re.escape(value), guide.replace(f"<bdi>{value}</bdi>", ""))
assert not re.search(r"[\u200e\u200f\u202a-\u202e\u2066-\u2069]", guide)
print("Hebrew guide: RTL and Hebrew language declared, four quick-start steps, mixed values isolated, no bidi control characters")
PY
```

```text
Hebrew guide: RTL and Hebrew language declared, four quick-start steps, mixed values isolated, no bidi control characters
```

| Checklist item on the static guide | Evidence and result |
|---|---|
| Hebrew wording and quick start | Source reviewed on macOS 27.2.1. Owner review **unverified**, requires owner feedback. |
| Plain Hebrew, numbered list, mixed device names and currency | Source check above passed. Visual order and clipboard bytes **unverified** in a target renderer. |
| Caret and logical selection | Editable input is outside the static guide. Selection and copy are **unverified**. |
| Code, diff and terminal direction | Guide has no code, diffs or terminal blocks. |
| Niqqud, prefix search and other T32 fixtures | **Unverified**. The corpus had no fixture files at this revision. |
| Keyboard-only, VoiceOver, Dynamic Type and dark mode | **Unverified**. Requires the rendered guide on target clients. |
| KCP errors | Guide has no KCP error surface. |

Result: **unverified** for owner acceptance. T24 owns the runnable daily-use handoff and quick-start entry points.

## Fixture hashes

No external fixtures used. The archive and license digests are recorded above.

## Files

- `docs/VISION.md` records the product and daily-use outcome.
- `docs/RESEARCH_SYNTHESIS.md` links reported findings to design and verification.
- `docs/MIGRATION_AUDIT.md` records the owner’s clean-start decision.
- `docs/PROGRESS.md` links live progress and records the phase 0 baseline.
- `docs/VERIFICATION_REPORT.md` maps requirement state to evidence and provides a release record.
- `docs/BENCHMARK_RESULTS.md` provides the measurement record.
- `docs/THIRD_PARTY_NOTICES.md` documents the XcodeGen pin and initial inventory.
- `docs/licenses/XcodeGen-2.46.0.txt` carries the pinned MIT notice.
- `docs/USER_GUIDE_HE.md` provides the Hebrew guide and quick start.
- `docs/RECOVERY.md` records recovery steps and evidence to collect.
- `evidence/T05/CHECKPOINT.md` records work and pending acceptance.
- `evidence/T05/REPORT.md` records verification.

## Requests

- Owner to review the Hebrew guide and quick start. Record the review against the revision used for the walkthrough.
- T22 to verify documentation and notices against the tagged release. T24 to record the working entry points and user walkthrough.
- No scope or contract changes requested.

## Open risks and next action

Independent review should replay the inventory, dependency and traceability checks. Release, device and owner checks remain open as recorded above.

Final checks:

- `python3 scripts/plan.py validate` → `96 tasks (5 done), 103 requirements, 17 agents, 0 errors`.
- `git diff --check` and `git diff HEAD -- docs/TRACEABILITY.md` both returned empty output.
- `git ls-files --modified --others --exclude-standard | awk '!/^(docs\/|evidence\/T05\/)/ { print "OUT OF SCOPE:", $0; bad++ } END { printf "%d working-tree files, %d out of scope\n", NR, bad; exit (bad != 0) }'` → `12 working-tree files, 0 out of scope`.
