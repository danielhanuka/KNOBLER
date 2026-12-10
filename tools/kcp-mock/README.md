# KCP mock

Run the owner scenario with Python 3.10+ on macOS or Linux. The mock uses the
standard library and needs no daemon, account, provider, or external service.

```sh
runtime="$(mktemp -d /tmp/kcp-mock.XXXXXX)"
python3 -B tools/kcp-mock/server.py --directory "$runtime"
```

The first line on stdout is a JSON object with `unix`, `websocket`, and
`token_file` keys. The runtime directory must be private to the current user.
The server removes its socket and token file on graceful shutdown. Use a new
directory after an abnormal termination. Pass `--port` for a fixed WebSocket
port or `--scenario fixtures/contracts/run-replay.json` for the shared replay
scenario.

- **Unix** uses UTF-8 JSON with one message per newline.
- **WebSocket** listens on IPv4 loopback. Append `?token=<contents of token_file>`
  to the printed endpoint before opening the connection. Use one UTF-8 JSON
  message per text message.
- Requests and responses use the KCP JSON-RPC envelopes. Events are bare KCP
  `Event` objects. Each changing command sends its response to the caller
  before delivering committed events to the caller and live subscribers.
- Subscribe with `events.subscribe` and set `params.from_seq` to the last event
  applied. The response precedes the replay, which contains only events with
  greater sequence numbers. Use cursor zero to subscribe from the beginning of
  the owner scenario. Resubscribe after reconnecting. The shared replay scenario
  demonstrates `snapshot_required` for an expired cursor.
- A single fixture project shares one revision timeline across connections.
  For commands, use the project and initial revision from the fixture, supply
  client-generated `op_id` and JSON-RPC `id`, and follow the ordered methods
  in the fixture. The mock uses the fixture's result and event payloads,
  ignoring method-specific inputs after envelope validation. Retries of
  accepted operations keep their original outcome and commit no second
  events. Sequence history and operation outcomes reset on process restart.
- The owner fixture's `run.start` emits both worker completions and review
  evidence. The fixture's worktree paths, diff, check result, and hash strings
  are synthetic. The final command is `run.stop`. The scripted client uses
  the two local transports to model client handoff.

Run the scripted client with Node 22.4+:

```sh
KCP_MOCK_PYTHON="$(command -v python3)" node tools/kcp-mock/check.mjs
```
