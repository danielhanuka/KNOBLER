# Installed-build gate (T116)

`gate.py --bin-dir DIR` installs `kn` and `knoblerd` into a temporary prefix, starts the daemon with the
arguments `kn service plist --lan` writes and launchd's environment, and runs the owner scenario through
`kn`. Exit 0 pass, 1 failed (`GATE FAILED stage=<name>`), 2 blocked (host cannot apply OS confinement:
run it in a plain shell). `faults.py` seeds the three host defects (execution, adapter lookup, LAN flag)
into a scratch build and requires the gate to name the right stage for each.

    cargo build -p knoblerd -p kn
    python3 tests/installed/gate.py --bin-dir target/debug            # --ollama require|skip, --report FILE
    python3 tests/installed/faults.py                                 # all three faults, strict
