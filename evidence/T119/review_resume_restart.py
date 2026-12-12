"""Probe project-only resume and idempotence through installed CLI and daemon."""
import importlib.util
import os
import sys
from types import SimpleNamespace

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("gate", "tests/installed/gate.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
gate = module.Gate(
    SimpleNamespace(bin_dir=os.path.abspath(sys.argv[1]), report=None, keep=False)
)
try:
    gate.install()
    argv = gate.service_arguments()
    gate.start_daemon(argv)
    project = "resume-restart"
    repo = gate.make_project(project, {"README.md": "probe\n"})
    gate.kcp("project", "create", "--project", project, "--repo", repo, "--name", project)
    stop = gate.kcp(
        "run", "stop", "--project", project, "--payload", '{"run_id":"custom"}'
    )
    gate.daemon.terminate()
    gate.daemon.wait(timeout=10)
    gate.start_daemon(argv)
    command = ("run", "resume", "--project", project, "--op-id", "resume-replay")
    resume = gate.kcp(*command)
    replay = gate.kcp(*command)
    print(f"STOP revision={stop['rev']}; restarted resume run_id={resume['run_id']} revision={resume['rev']}")
    print(f"Replay run_id={replay['run_id']} revision={replay['rev']} same_seq={replay['seq'] == resume['seq']}")
    assert stop["rev"] == 1
    assert (resume["run_id"], resume["rev"]) == ("custom", 2)
    assert replay == resume
    stop_again = gate.kcp(
        "run", "stop", "--project", project, "--rev", "2",
        "--payload", '{"run_id":"custom"}',
    )
    stale = gate.kn(
        "run", "resume", "--project", project, "--rev", "0",
        "--payload", '{"run_id":"custom"}', ok=False,
    )
    print(f"STOP revision={stop_again['rev']}; explicit stale revision=0; exit={stale.returncode}")
    print(stale.stdout.strip() or stale.stderr.strip())
    assert stale.returncode != 0 and "stale_revision" in stale.stderr
finally:
    gate.finish("probe", "probe", "")
