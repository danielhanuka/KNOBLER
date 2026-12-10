# Report T11

## 1. Task
T11 (daemon, Unix socket, loopback gateway, `kn` CLI), branch `task-T11`, base `a328f6cd0053e04b7ca2d6942734d12b6c08b98d` (attempt 1 commit, crashed; its partial `rpc.rs` was kept and extended). Tool: Claude Code, model Opus 5.5 (`claude-opus-5-5`), attempt 2.

## 2. Environment
macOS 27.2.1 (26B131), arm64. `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`. Command Line Tools only; no Xcode, no device, no network (`--offline`).

Build location: the sandbox denies writes to the root `Cargo.lock` and `target/`, so every command runs in `evidence/T11/.verify`: a copy of the root `Cargo.toml` and `Cargo.lock`, plus `crates -> ../../../crates` (symlink to the real sources). The supervisor's root `cargo test` uses the same sources.

## 3. Acceptance

Command for all clauses (one scripted test, `crates/kn/tests/acceptance.rs`, plus unit/integration tests):

```
cd evidence/T11/.verify
export CARGO_TARGET_DIR=$PWD/target
cargo build --offline -p knoblerd
cargo test --offline -p knoblerd -p kn -- --nocapture
```
Full verbatim output: `evidence/T11/acceptance-output.txt` (home path replaced by `~`). Exit 0; deciding lines below.

### 3.1 `kn` and a scripted WebSocket client disconnect and reconnect to a daemon on a temporary data root: one service, persistent data
```
second instance: exit Some(75) השירות כבר פועל עבור ⁨~/…/root⁩. לא הופעל מופע שני והנתונים לא שונו. בדקו עם ⁨kn doctor⁩.
socket mode 0600, root mode 0700
ws live event seq 2 delivered
ws resumed after forced disconnect from_seq 2: [3, 4]
doctor with the service down (exit 1):
✗ שירות (knoblerd): אינו עונה. הנתונים שמורים במאגר. הצעד הבא: ⁨kn service start⁩.
daemon ready: {"origin":"http://127.0.0.1:<same port>","pid":<new pid>,...}
after restart project.get rev 4: {"project":{... "rev":4,"seq":4}}
ws reconnected after daemon restart, live seq 5
```
Sequence: daemon on a temp root; second `knoblerd` on the same root refused (exit 75) and `kn service start` reports "already running"; `kn project create/update` → seq 1, 2; WebSocket client subscribes from 0, gets seq 1 replay then seq 2 live; TCP is shut down without a close frame; two updates (seq 3, 4) while disconnected; reconnect with `from_seq 2` yields exactly `[3, 4]`. Then the daemon is SIGKILLed (all clients gone), restarted on the same root and port: `kn project get` returns rev 4, the same web session reconnects without replaying past seq 4 and receives seq 5 live, and a further instance is still refused (exit 75).
Result: **pass**. Logout/login under launchd: **unverified here**, accepted in T30 as the brief states.

### 3.2 Cross-origin and DNS-rebinding probes refused
```
probe control GET / with session: 200
probe control upgrade with session: 101
probe DNS rebinding GET (Host evil.example): 421
probe DNS rebinding upgrade (Host evil.example): 421
probe forged Host without port: 421
probe missing Host: 421
probe duplicate Host: 400
probe foreign Origin GET: 403
probe foreign Origin upgrade: 403
probe null Origin upgrade: 403
probe upgrade without Origin: 403
probe unauthenticated upgrade: 401
probe forged token upgrade: 401
probe unauthenticated GET: 401
ws cross-project / local method: [... "kind":"not_authorized" ..., ... "kind":"not_authorized" ...]
```
(each refusal also carries a Hebrew body, see output file). A web session for project `p1` cannot subscribe to `p2` or call `local.web_session`. Result: **pass**.

### 3.3 `kn doctor` names a seeded fault
```
doctor healthy (exit 0):  ... כל הבדיקות עברו.
doctor with socket mode 0666 (exit 1):
✗ שקע (socket): ⁨…/daemon.sock⁩ אינו פרטי (נדרשים בעלים נוכחי והרשאות 0600) ולכן החיבור נחסם. הצעד הבא: ⁨kn service stop⁩ ואז ⁨kn service start⁩.
kn refuses an unsafe socket (exit 77): השקע (socket) אינו פרטי ולכן החיבור נחסם. ...
doctor with a tampered journal row (exit 1):
✗ שלמות המאגר: בדיקת היומן (journal) נכשלה: ⁨journal integrity failure: event hash chain⁩. אל תמחקו קבצים; ... הצעד הבא: עצרו את השירות, גבו את ⁨…/store⁩ ושחזרו מגיבוי תקין.
doctor with a crashing adapter (exit 1):
✗ מתאם (adapter): ⁨sim:crash_after_side_effect⁩ אינו תקין (⁨outcome_unknown⁩). ... הצעד הבא: ...
doctor with the service down (exit 1):
✗ שירות (knoblerd): אינו עונה. ... הצעד הבא: ⁨kn service start⁩.
```
Four seeded faults (service down, socket mode, journal tamper via a separate SQLite connection, sim adapter crash) each named with a next step; inserted values are wrapped in FSI/PDI isolates (HEBREW_UX rule 3). Result: **pass**.

### Other checks
- `cargo clippy --offline -p knoblerd -p kn --all-targets -- -D warnings` → exit 0 (`evidence/T11/clippy-output.txt`).
- `cargo fmt -p knoblerd -p kn --check` → no diff.
- Whole workspace `cargo test --offline` (after deleting `target/debug/knoblerd` and `kn` to prove the root test run builds the daemon binary first) → exit 0, every `test result: ok` (`evidence/T11/workspace-test-output.txt`).
- `python3 scripts/plan.py scope T11` → `55 files changed, 0 out of scope` (most are the removal of attempt 1's copied sources under `evidence/T11/.verify`).
- Unit tests: session persistence stores only hashes, expiry via injected clock, project binding; adapter probe; unwired families → `policy_denied`; plist escaping; oversized frames; daemon refuses a 0755 data root without creating a socket (exit 77).

## 4. Fixture hashes
No fixture files used. The sim adapter scripts are T26's `crates/knobler-providers/sim/scenarios/replays.txt` (unchanged).

## 5. Files
- `crates/knoblerd/Cargo.toml` — adds `sha2 =0.10.9`, dev `tempfile`.
- `crates/knoblerd/src/lib.rs` — paths, private-endpoint checks, framing, Hebrew isolate helper, native `Client`, LaunchAgent plist.
- `crates/knoblerd/src/main.rs` — daemon: single-instance lock, 0700 root, 0600 socket, Unix-socket serving loop, gateway thread.
- `crates/knoblerd/src/rpc.rs` — KCP runtime, web sessions, doctor probe, Hebrew error text, mock-compatible error codes.
- `crates/knoblerd/src/gateway.rs` — loopback HTTP/WebSocket gateway with Host, Origin and session validation.
- `crates/knoblerd/tests/daemon.rs` — plist and fail-closed root tests.
- `crates/knoblerd/THIRD_PARTY.md` — licenses, commits, registry digests.
- `crates/kn/Cargo.toml` — dev deps `tungstenite` (client), `rusqlite`, `tempfile` (all already pinned in the workspace).
- `crates/kn/src/main.rs` — CLI.
- `crates/kn/tests/acceptance.rs` — the acceptance scenario.
- `evidence/T11/*` — checkpoint, report, outputs, `.verify` build workspace (`target/` is git-ignored).

## 6. Requests
- `Operation not permitted` on writing `<worktree>/target*` and the root `Cargo.lock` (sandbox). Worked inside `evidence/T11/.verify` as above. The root `Cargo.lock` already shows attempt 1's additions as uncommitted changes; it needs regeneration at merge (adds `sha2`, and dev deps `rusqlite`/`tempfile`/`tungstenite` for `kn`).
- MEMORY: In a task sandbox cargo cannot write the root Cargo.lock/target; build in `evidence/<ID>/.verify` with copied Cargo.toml+Cargo.lock and a `crates` symlink to `../../../crates`, `CARGO_TARGET_DIR` inside it.

## 7. Open risks and next action
- Live delivery polls the journal every 50 ms per connection under the runtime mutex; fine for a handful of clients, replace with a commit notification when the engine lands.
- Only `project.*` and `events.subscribe` are wired; other KCP families are parsed, validated and refused with `policy_denied` until their owning tasks connect them. `kn` already exposes them all.
- The gateway serves a placeholder page at `/`; the web client is another task. Loopback is HTTP (no TLS), as intended for 127.0.0.1.
- Peer credentials on the Unix socket are not checked (file mode 0600 in a 0700 directory is the guard).
- `kn service install` (launchctl bootstrap) was not run here: **unverified**, T30.
- Release tags in `THIRD_PARTY.md` not checked against upstream remotes: **unverified**.
