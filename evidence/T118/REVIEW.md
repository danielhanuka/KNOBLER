# Review T118 — Codex GPT-6 (implementer: claude:sonnet)

## Rebuild

Reviewed `task-T118` at `49716a0` on macOS 27.2.1 with Rust and Cargo 1.100.1. Both focused builds exited 0.

```sh
base="$PWD/evidence/T118"
CARGO_TARGET_DIR="$base/.focused-target" cargo build -p knoblerd
CARGO_TARGET_DIR="$base/.focused-target" cargo test -p kn --test service_lan --no-run
```

```text
  Executable tests/service_lan.rs (evidence/T118/.focused-target/debug/build/kn/168077a4f70398a0/out/service_lan-168077a4f70398a0)
```

## Retry on bind refusal — pass

The fresh-port install paths use `install_retrying`. Each attempt allocates a new LAN candidate when needed and invokes `kn`, which allocates a fresh loopback gateway candidate. An exit of 69 repeats the attempt, up to eight attempts. The rejected-address cases exit before bootstrap. The direct daemon test binds the gateway with port zero and deliberately targets an unavailable LAN address.

### Adversarial probe

I intercepted the fake launchctl's plist parsing call with the following executable `python3` shim, placed in `evidence/T118/.probe` ahead of the normal PATH. On the first bootstrap it held the exact LAN port before handing launchctl the unmodified arguments. The process held the listener for 18 seconds, covering the initial bind attempt and ten-second readiness timeout.

```python
#!/usr/bin/env python3-review-real
import os
import plistlib
import socket
import subprocess
import sys
from pathlib import Path

real = sys.executable
if len(sys.argv) == 3 and sys.argv[1] == "-" and sys.argv[2].endswith(".plist"):
    state = Path(os.environ["T118_PROBE_STATE"])
    with open(sys.argv[2], "rb") as plist:
        args = plistlib.load(plist)["ProgramArguments"]
    address = args[args.index("--lan") + 1]
    with state.open("a+") as attempts:
        attempts.seek(0)
        is_first = not attempts.read()
        attempts.write(address + "\n")
    if is_first:
        holder = subprocess.Popen(
            [real, "-c", "import socket,sys,time; s=socket.socket(); s.bind(('127.0.0.1',int(sys.argv[1]))); s.listen(); print('HELD',flush=True); time.sleep(18)", address.rsplit(":",1)[1]],
            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, text=True,
        )
        assert holder.stdout.readline().strip() == "HELD"
        print(f"Probe held {address} before daemon bootstrap", file=sys.stderr)
os.execv(real, [real, *sys.argv[1:]])
```

```sh
probe="$PWD/evidence/T118/.probe"
ln -s "$(command -v python3)" "$probe/python3-review-real"
chmod +x "$probe/python3"
exe=evidence/T118/.focused-target/debug/build/kn/168077a4f70398a0/out/service_lan-168077a4f70398a0
PATH="$probe:$PATH" T118_PROBE_STATE="$probe/attempts" "$exe" \
  --exact install_with_lan_writes_the_argument_reloads_and_doctor_names_the_listener --nocapture
cat "$probe/attempts"
```

```text
install refused a port (exit 69), retrying:
Probe held 127.0.0.1:60997 before daemon bootstrap
install (exit 0):
✓ האזנה לטלפון: מאזין ב־⁨127.0.0.1:61580⁩ בממשק ⁨lo0⁩ (רשת מקומית מאושרת).
test install_with_lan_writes_the_argument_reloads_and_doctor_names_the_listener ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 18.62s

127.0.0.1:60997
127.0.0.1:61580
127.0.0.1:61587
```

The test exited 0 and its assertions verified the listener and reload.

## 20 consecutive runs beside the workspace suite — pass

The first attempt shared a target directory and Cargo serialized the invocations. That workspace run also exited 101 at `crates/kn/tests/daily.rs:227` with `assertion \`left == right\` failed: repository changed before approval`. For the repeat I used separate target directories and disabled optional Git writes for both commands. The daily test passed on that repeat.

The following script ran with Bash. The workspace suite started executing tests before focused run 1 and remained in its first run when focused run 20 finished.

```bash
#!/bin/bash
set -u
base="$PWD/evidence/T118"
export GIT_OPTIONAL_LOCKS=0
(
  run=0
  while test ! -f "$base/.stress-done"; do
    run=$((run+1))
    echo "Workspace run $run started"
    CARGO_TARGET_DIR="$base/.review-target" cargo test --workspace
    echo "Workspace run $run exit $?"
  done
) > "$base/workspace-concurrent.log" 2>&1 &
workspace_pid=$!
trap 'touch "$base/.stress-done"; wait "$workspace_pid"' EXIT
while ! grep -q 'Running ' "$base/workspace-concurrent.log"; do sleep 0.1; done
for run in {1..20}; do
  kill -0 "$workspace_pid" || exit 1
  echo "Focused run $run"
  CARGO_TARGET_DIR="$base/.focused-target" cargo test -p kn --test service_lan || exit $?
done
echo 'Completed 20 consecutive focused runs'
```

All 20 focused commands exited 0. The final run reported:

```text
Focused run 20
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.36s
Completed 20 consecutive focused runs
```

```text
Workspace run 1 exit 0
```

## Scope

`python3 scripts/plan.py scope T118` returned `4 files changed, 0 out of scope` for the submitted diff. The sole product file changed is `crates/kn/tests/service_lan.rs`.

## Defects

No acceptance-blocking defects. The comment at `crates/kn/tests/service_lan.rs:103` describes exit 69 as a bind failure. At `crates/kn/src/main.rs:678`, the CLI returns that code for any post-bootstrap readiness timeout, so the test can also retry other startup failures. The eight-attempt limit still surfaces a persistent failure.

## Open at requirement level

REL-03's requirement-wide traceability audit is outside this task's acceptance. This review supplies independent evidence for T118.

VERDICT: PASS
