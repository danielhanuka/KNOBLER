import importlib.util
import json
import os
import sys
from types import SimpleNamespace

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("gate", "tests/installed/gate.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
gate = module.Gate(SimpleNamespace(bin_dir=os.path.abspath(sys.argv[1]), report=None, keep=False))
try:
    gate.install()
    gate.start_daemon(gate.service_arguments())
    repo = gate.make_project("resume-probe", {"README.md": "probe\n"})
    gate.kcp("project", "create", "--project", "resume-probe", "--repo", repo, "--name", "resume-probe")
    stop = gate.kcp("run", "stop", "--project", "resume-probe", "--payload", '{"run_id":"custom"}')
    resume = gate.kcp("run", "resume", "--project", "resume-probe")
    print(f"STOP custom revision={stop['rev']}; project-only resume run_id={resume['run_id']} revision={resume['rev']}")
    gate.git(repo, "checkout", "-qb", "knobler/integration")
    with open(os.path.join(repo, "README.md"), "w") as fixture:
        fixture.write('שלום "review"\n' * 6000)
    gate.git(repo, "commit", "-qam", "large")
    commit = gate.git(repo, "rev-parse", "HEAD")
    parent = gate.git(repo, "rev-parse", "HEAD^1")
    diff = gate.run(["git", "diff", parent, commit], cwd=repo).stdout.encode()
    cap = 64 * 1024
    cut = diff[:cap].decode("utf-8", errors="ignore")
    payload = dict(plan_id="plan-1", step="step-1", worker="sim", state="done", commit=commit,
                   branch="knobler/integration", diff=cut, diff_truncated=len(diff)>cap,
                   evidence="/tmp/exec/evidence", worktree="/tmp/project/.knobler/worktrees")
    encoded = json.dumps(payload, ensure_ascii=False, separators=(",", ":")).encode()
    print(f"git_diff_bytes={len(diff)} retained_utf8_bytes={len(cut.encode())} "
          f"diff_truncated={str(payload['diff_truncated']).lower()} "
          f"serialized_payload_bytes={len(encoded)} store_inline_limit={cap}")
    assert len(encoded) > cap
finally:
    gate.finish("probe", "probe", "")
