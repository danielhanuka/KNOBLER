# KNOBLER connector state and first activated integrations (AUT-03)

This directory provides a Python-standard-library implementation of the common integration state model and two activated local connector types:

- **`filesystem`** — read-only UTF-8 `read_text`, confined to an explicitly configured root. Absolute paths and parent traversal are denied. Reads use descriptor-relative `O_NOFOLLOW` traversal for every root/path component and `fstat` the opened leaf, so replacing a checked file or directory with a symlink cannot redirect the read.
- **`mcp`** — MCP `2026-07-28` over a configured stdio command. Discovery must offer the pinned protocol. `list_tools` is available and `call_tool` requires an explicit tool allowlist. External results carry `tainted: true` and provenance.

No external account, API key, network service or paid operation is needed. `authenticated: true` with `auth_status: "not_required"` means the local transport needs no separate credential; it does **not** claim an external identity. The state model also validates `authenticated`, `unauthenticated` and `failed` states for future credentialed connectors. Secrets are not accepted or persisted by these connectors.

## State contract

Each `<integration-id>.json` in the selected state directory contains private connector configuration and a public `state` object. `show` returns only the public object:

```json
{
  "integration_id": "filesystem-local",
  "kind": "filesystem",
  "activated": true,
  "configured": true,
  "authenticated": true,
  "auth_status": "not_required",
  "last_probe": {
    "status": "succeeded",
    "probed_at": "2026-12-06T12:00:00.000Z",
    "detail": "Filesystem root is accessible",
    "failure": null
  },
  "tested_operations": [
    {
      "operation": "read_text",
      "decision": "permitted",
      "status": "succeeded",
      "tested_at": "2026-12-06T12:00:00.000Z",
      "detail": "Read 6 UTF-8 bytes from hello.txt",
      "failure": null
    }
  ],
  "current_failure": null
}
```

A failed operation appends a `failed` operation record and sets `current_failure`; it never erases earlier successful tests. A later successful probe or operation clears `current_failure` while retaining operation history. A failed probe includes the same failure in `last_probe.failure` and `current_failure`. Writes are atomic, state files use mode `0600`, and all required display fields are validated when loaded.

## CLI

All commands require an explicit state directory. The CLI is an engineering interface, not the end-user Hebrew connector UI.

```bash
python3 integrations/connectors/cli.py --state-dir STATE \
  configure-filesystem filesystem-local /absolute/read/root
python3 integrations/connectors/cli.py --state-dir STATE \
  probe filesystem-local
python3 integrations/connectors/cli.py --state-dir STATE \
  execute filesystem-local read_text --arguments '{"path":"hello.txt"}'

python3 integrations/connectors/cli.py --state-dir STATE \
  configure-mcp mcp-fixture \
  --command '["python3", "/absolute/path/to/peer", "--mode", "2026-07-28"]' \
  --allowed-tool fixture.echo
python3 integrations/connectors/cli.py --state-dir STATE \
  execute mcp-fixture call_tool \
  --arguments '{"name":"fixture.echo","arguments":{"message":"hello"}}'
python3 integrations/connectors/cli.py --state-dir STATE show
```

MCP commands are argument arrays, never shell strings. Each probe/operation uses a bounded request batch and closes the peer at EOF. The peer runs in its own process group; timeout or transport failure kills that group, so no connector process is left running. Activating a command is trusted setup; operation-time tool calls remain subject to the allowlist.

## Verification

```bash
python3 -m unittest discover -s integrations/connectors/tests -v
python3 integrations/connectors/verify.py
```

`verify.py` activates both connector types in a temporary directory, performs a successful probe, one permitted operation and one genuine failure for each, reloads the state from disk, prints both full public states, and exits nonzero if any AUT-03 invariant is absent. The MCP peer is T63's independent `integrations/mcp/fixture_peer_server.py`; the unknown-tool check is allowlisted deliberately so the remote failure path is exercised rather than a local policy denial. Separate unit tests verify local denial, traversal/symlink rejection, unapproved-tool denial, unpinned protocol rejection and timeout handling.
