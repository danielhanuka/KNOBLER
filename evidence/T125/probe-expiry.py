"""Probe late denial and expiry between the two clock reads."""
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile

evidence = Path(__file__).resolve().parent
log = Path(sys.argv[1])
probe = sys.argv[2]
assert probe in {"deny", "boundary"}
line = next(
    line for line in log.read_text().splitlines()
    if "Running `" in line and "t125_review_capture" in line
)
args = shlex.split(line.split("`")[1])
env = os.environ.copy()
while "=" in args[0]:
    key, value = args.pop(0).split("=", 1)
    env[key] = value

with tempfile.TemporaryDirectory(dir=evidence, prefix="probe-") as tmp:
    src = Path(tmp) / "src"
    shutil.copytree("crates/knoblerd/src", src)
    rpc = src / "rpc.rs"
    original = rpc.read_text()
    before = 'let refused = answer(&mut rt, "op-late", &ask, "approve");'
    assert original.count(before) == 1
    if probe == "deny":
        replacement = before.replace('"approve"', '"deny"')
    else:
        # The first read is grant sweeping, the second is the expiry check,
        # and subsequent reads are at or after expiry.
        replacement = (
            'let reads = AtomicU64::new(0);\n'
            '        rt.clock = Box::new(move || '
            'if reads.fetch_add(1, Ordering::SeqCst) < 2 { 1_000 } else { 100_000_000 });\n'
            '        ' + before
        )
    replacement += (
        '\n        assert_eq!(kinds(&rt), before, '
        '"expired answer changed the journal: {:?}", refused.response);'
    )
    rpc.write_text(original.replace(before, replacement))
    args[args.index("crates/knoblerd/src/main.rs")] = str(src / "main.rs")
    out_dir = args.index("--out-dir")
    del args[out_dir:out_dir + 2]
    args[args.index("--emit=dep-info,link")] = "--emit=link"
    extra_filename = next(i for i, arg in enumerate(args) if arg.startswith("extra-filename="))
    del args[extra_filename - 1:extra_filename + 1]
    binary = Path(tmp) / "expiry-probe"
    args.extend(["-o", str(binary)])
    subprocess.run(args, env=env, check=True)
    sys.exit(subprocess.run([
        str(binary), "--exact",
        "rpc::tests::answering_an_ask_after_the_approval_expired_names_the_expiry",
        "--nocapture",
    ]).returncode)
