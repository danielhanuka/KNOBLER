#!/usr/bin/env python3
"""Independent external MCP client verifying `knobler-mcp-server` (T63 / AUT-04).

Uses only Python 3 stdlib (json, sqlite3, subprocess, tempfile) to act as an
external MCP client outside KNOBLER's Rust codebase and verifies:
  1. MCP 2026-07-28 stateless `server/discover` + `_meta` per-request `tools/list`
     and `tools/call` (allowed tools succeed).
  2. MCP 2025-11-25 stateful `initialize` + `notifications/initialized` + `tools/list`
     and `tools/call`.
  3. Unpinned protocol revision (`2024-11-05`) is rejected with `-32022`.
  4. Denied tool call (outside policy scope) fails with `-32000` (Hebrew error text)
     and is durably recorded in KNOBLER's SQLite hash-chained audit journal as
     `policy_decision` / `policy.deny.scope`.
  5. Tainted input reaching a privileged network sink yields `Ask` (`-32000`,
     `data.decision == "ask"`) and is logged as `policy.ask.tainted_sink`.
  6. `knobler.audit.verify` confirms the hash chain remains valid after all checks.
"""

import argparse
import json
import os
import sqlite3
import subprocess
import sys
import tempfile

PINNED_2026 = "2026-07-28"
COMPAT_2025 = "2025-11-25"
META_PROTOCOL_VERSION = "io.modelcontextprotocol/protocolVersion"
META_CLIENT_INFO = "io.modelcontextprotocol/clientInfo"
META_CLIENT_CAPABILITIES = "io.modelcontextprotocol/clientCapabilities"
META_KNOBLER_TAINTED = "io.knobler/tainted"


class StdioMcpPeer:
    def __init__(self, cmd):
        self.proc = subprocess.Popen(
            cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            bufsize=1,
        )
        self._next_id = 1

    def request(self, method, params=None):
        req_id = self._next_id
        self._next_id += 1
        payload = {"jsonrpc": "2.0", "id": req_id, "method": method}
        if params is not None:
            payload["params"] = params
        assert self.proc.stdin is not None and self.proc.stdout is not None
        self.proc.stdin.write(json.dumps(payload, ensure_ascii=False) + "\n")
        self.proc.stdin.flush()
        line = self.proc.stdout.readline()
        if not line:
            stderr = self.proc.stderr.read() if self.proc.stderr else ""
            raise RuntimeError(f"server closed stdout unexpectedly; stderr={stderr!r}")
        resp = json.loads(line)
        if resp.get("id") != req_id:
            raise AssertionError(f"expected id {req_id}, got {resp!r}")
        return resp

    def notify(self, method, params=None):
        payload = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            payload["params"] = params
        assert self.proc.stdin is not None
        self.proc.stdin.write(json.dumps(payload, ensure_ascii=False) + "\n")
        self.proc.stdin.flush()

    def close(self):
        if self.proc.stdin:
            self.proc.stdin.close()
        try:
            self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait(timeout=5)
        stderr = self.proc.stderr.read() if self.proc.stderr else ""
        if self.proc.returncode != 0:
            raise RuntimeError(f"server exited with {self.proc.returncode}: {stderr}")


def run_verification(server_bin):
    with tempfile.TemporaryDirectory(prefix="knobler-mcp-ext-") as tmpdir:
        store_dir = os.path.join(tmpdir, "store")
        policy_path = os.path.join(tmpdir, "policy.json")
        policy = {
            "project": "ext-demo",
            "plan_digest": "ab" * 32,
            "approved": True,
            "budget": 10,
            "expires_at": 1900000000,
            "capabilities": [
                "tool:knobler.audit.verify",
                "tool:knobler.journal.search",
                "tool:knobler.egress.dispatch",
                "network:https://api.example.invalid",
            ],
        }
        with open(policy_path, "w", encoding="utf-8") as fh:
            json.dump(policy, fh)

        cmd = [
            server_bin,
            "--store",
            store_dir,
            "--policy",
            policy_path,
            "--now",
            "1796500000",
        ]

        # 1. Stateless MCP 2026-07-28 flow
        peer = StdioMcpPeer(cmd)
        try:
            discover = peer.request(
                "server/discover",
                {
                    "_meta": {
                        META_PROTOCOL_VERSION: PINNED_2026,
                        META_CLIENT_INFO: {"name": "external-python-mcp", "version": "1.0.0"},
                        META_CLIENT_CAPABILITIES: {},
                    }
                },
            )
            assert "result" in discover, f"discover failed: {discover}"
            supported = discover["result"]["supportedVersions"]
            assert PINNED_2026 in supported and COMPAT_2025 in supported, discover

            # Unpinned revision must be rejected with -32022
            bad_ver = peer.request(
                "tools/list",
                {"_meta": {META_PROTOCOL_VERSION: "2024-11-05"}},
            )
            assert bad_ver.get("error", {}).get("code") == -32022, bad_ver

            # List KNOBLER tools under 2026-07-28
            listed = peer.request(
                "tools/list",
                {"_meta": {META_PROTOCOL_VERSION: PINNED_2026}},
            )
            tool_names = [t["name"] for t in listed["result"]["tools"]]
            assert "knobler.audit.verify" in tool_names, tool_names
            assert "knobler.project.note" in tool_names, tool_names

            # Call allowed tool: knobler.audit.verify
            allowed = peer.request(
                "tools/call",
                {
                    "name": "knobler.audit.verify",
                    "arguments": {},
                    "_meta": {META_PROTOCOL_VERSION: PINNED_2026},
                },
            )
            assert "result" in allowed and not allowed["result"]["isError"], allowed
            allowed_body = json.loads(allowed["result"]["content"][0]["text"])
            assert allowed_body["ok"] is True and allowed_body["project"] == "ext-demo", allowed_body

            # Call denied tool (knobler.project.note is NOT in capabilities)
            denied = peer.request(
                "tools/call",
                {
                    "name": "knobler.project.note",
                    "arguments": {
                        "entity_id": "note-1",
                        "text": "שלום עולם",
                        "op_id": "op-denied-1",
                    },
                    "_meta": {META_PROTOCOL_VERSION: PINNED_2026},
                },
            )
            assert "error" in denied, f"expected policy denial, got {denied}"
            assert denied["error"]["code"] == -32000, denied
            assert denied["error"]["data"]["decision"] == "deny", denied
            assert denied["error"]["data"]["reason"] == "scope", denied
            assert denied["error"]["data"]["audit_kind"] == "policy.deny.scope", denied
            denied_seq = denied["error"]["data"]["audit_seq"]
            assert isinstance(denied_seq, int) and denied_seq > 0, denied

            # Call privileged network sink with tainted input -> Ask logged
            asked = peer.request(
                "tools/call",
                {
                    "name": "knobler.egress.dispatch",
                    "arguments": {
                        "destination": "https://api.example.invalid",
                        "payload": "untrusted web snippet",
                    },
                    "_meta": {
                        META_PROTOCOL_VERSION: PINNED_2026,
                        META_KNOBLER_TAINTED: True,
                    },
                },
            )
            assert "error" in asked, f"expected Ask on tainted sink, got {asked}"
            assert asked["error"]["code"] == -32000, asked
            assert asked["error"]["data"]["decision"] == "ask", asked
            assert asked["error"]["data"]["reason"] == "tainted_sink", asked
            assert asked["error"]["data"]["audit_kind"] == "policy.ask.tainted_sink", asked
            asked_seq = asked["error"]["data"]["audit_seq"]
        finally:
            peer.close()

        # 2. Stateful MCP 2025-11-25 compatibility flow against the same store
        peer2 = StdioMcpPeer(cmd)
        try:
            init = peer2.request(
                "initialize",
                {
                    "protocolVersion": COMPAT_2025,
                    "capabilities": {},
                    "clientInfo": {"name": "external-python-2025", "version": "1.0.0"},
                },
            )
            assert init["result"]["protocolVersion"] == COMPAT_2025, init
            peer2.notify("notifications/initialized")
            listed2 = peer2.request("tools/list")
            assert len(listed2["result"]["tools"]) >= 5, listed2
            verify2 = peer2.request(
                "tools/call",
                {"name": "knobler.audit.verify", "arguments": {}},
            )
            assert "result" in verify2 and not verify2["result"]["isError"], verify2
            verify2_body = json.loads(verify2["result"]["content"][0]["text"])
            assert verify2_body["ok"] is True, verify2_body
        finally:
            peer2.close()

        # 3. Inspect KNOBLER's SQLite audit journal directly
        db_path = os.path.join(store_dir, "journal.sqlite3")
        conn = sqlite3.connect(db_path)
        try:
            rows = conn.execute(
                "SELECT seq, project_id, entity_type, entity_id, kind FROM journal ORDER BY seq"
            ).fetchall()
        finally:
            conn.close()

        kinds = [r[4] for r in rows]
        assert "policy.allow" in kinds, rows
        assert "policy.deny.scope" in kinds, rows
        assert "policy.ask.tainted_sink" in kinds, rows
        assert any(r[0] == denied_seq and r[4] == "policy.deny.scope" for r in rows), rows
        assert any(r[0] == asked_seq and r[4] == "policy.ask.tainted_sink" for r in rows), rows

        summary = {
            "status": "PASS",
            "pinned_versions": supported,
            "tools_listed": tool_names,
            "allowed_call_head_seq": verify2_body["head_seq"],
            "denied_call": {
                "tool": "knobler.project.note",
                "code": denied["error"]["code"],
                "decision": denied["error"]["data"]["decision"],
                "reason": denied["error"]["data"]["reason"],
                "audit_seq": denied_seq,
                "audit_kind": denied["error"]["data"]["audit_kind"],
                "hebrew_message": denied["error"]["message"],
            },
            "tainted_sink_ask": {
                "tool": "knobler.egress.dispatch",
                "code": asked["error"]["code"],
                "decision": asked["error"]["data"]["decision"],
                "reason": asked["error"]["data"]["reason"],
                "audit_seq": asked_seq,
                "audit_kind": asked["error"]["data"]["audit_kind"],
            },
            "journal_rows": [
                {"seq": r[0], "project": r[1], "entity_type": r[2], "kind": r[4]}
                for r in rows
            ],
        }
        print(json.dumps(summary, ensure_ascii=False, indent=2))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--server", required=True, help="Path to knobler-mcp-server binary")
    args = parser.parse_args()
    run_verification(args.server)


if __name__ == "__main__":
    main()
