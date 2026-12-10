#!/usr/bin/env python3
"""Executable AUT-03 acceptance evidence for every activated connector."""

from __future__ import annotations

import json
from pathlib import Path
import sys
import tempfile

CONNECTOR_ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(CONNECTOR_ROOT))

from knobler_connectors import ConnectorService  # noqa: E402


def require(condition: bool, message: str) -> None:
    if not condition:
        raise AssertionError(message)


def check_common_state(state: dict) -> None:
    integration_id = state["integration_id"]
    for field in (
        "configured",
        "authenticated",
        "last_probe",
        "tested_operations",
        "current_failure",
    ):
        require(field in state, f"{integration_id}: missing state field {field}")
    require(state["activated"] is True, f"{integration_id}: not activated")
    require(state["configured"] is True, f"{integration_id}: not configured")
    require(state["authenticated"] is True, f"{integration_id}: not auth-ready")
    require(state["auth_status"] == "not_required", f"{integration_id}: wrong auth semantics")
    require(state["last_probe"]["status"] == "succeeded", f"{integration_id}: probe failed")
    operations = state["tested_operations"]
    require(
        any(
            item["decision"] == "permitted" and item["status"] == "succeeded"
            for item in operations
        ),
        f"{integration_id}: no permitted successful operation",
    )
    require(
        any(item["status"] == "failed" and item["failure"] is not None for item in operations),
        f"{integration_id}: no recorded failure path",
    )
    require(state["current_failure"] is not None, f"{integration_id}: current failure is null")
    require(
        state["current_failure"]["operation"] == operations[-1]["operation"],
        f"{integration_id}: current failure does not describe the latest failed operation",
    )


def main() -> int:
    fixture_peer = CONNECTOR_ROOT.parent / "mcp" / "fixture_peer_server.py"
    with tempfile.TemporaryDirectory(prefix="knobler-connectors-acceptance-") as temporary:
        base = Path(temporary)
        files = base / "files"
        files.mkdir()
        (files / "hello.txt").write_text("שלום, KNOBLER!\n", encoding="utf-8")
        service = ConnectorService(base / "state")

        service.configure_filesystem("filesystem-local", files)
        require(service.probe("filesystem-local")["ok"], "filesystem probe failed")
        read = service.execute(
            "filesystem-local", "read_text", {"path": "hello.txt"}
        )
        require(read["ok"], "filesystem permitted read failed")
        require(read["result"]["text"] == "שלום, KNOBLER!\n", "filesystem UTF-8 mismatch")
        missing = service.execute(
            "filesystem-local", "read_text", {"path": "missing.txt"}
        )
        require(not missing["ok"], "filesystem missing-file failure path unexpectedly passed")
        require(missing["failure"]["code"] == "not_found", "wrong filesystem failure code")

        service.configure_mcp(
            "mcp-fixture",
            [sys.executable, str(fixture_peer), "--mode", "2026-07-28"],
            allowed_tools=["fixture.echo", "fixture.absent"],
        )
        require(service.probe("mcp-fixture")["ok"], "MCP probe failed")
        echo = service.execute(
            "mcp-fixture",
            "call_tool",
            {"name": "fixture.echo", "arguments": {"message": "connector-ok"}},
        )
        require(echo["ok"], "MCP permitted echo failed")
        require(echo["result"]["tainted"] is True, "MCP output was not marked tainted")
        require(
            echo["result"]["content"][0]["text"] == "connector-ok",
            "MCP echo result mismatch",
        )
        absent = service.execute(
            "mcp-fixture",
            "call_tool",
            {"name": "fixture.absent", "arguments": {}},
        )
        require(not absent["ok"], "MCP unknown-tool failure path unexpectedly passed")
        require(absent["failure"]["code"] == "mcp_remote_error", "wrong MCP failure code")

        # Reload from disk so the displayed evidence is persisted state, not memory.
        reloaded = ConnectorService(base / "state")
        states = reloaded.show()
        require(len(states) == 2, "expected exactly two activated integrations")
        for state in states:
            check_common_state(state)
            print(f"=== {state['integration_id']} persisted integration state ===")
            print(json.dumps(state, ensure_ascii=False, indent=2, sort_keys=True))

    print(
        "PASS: AUT-03 — 2/2 activated integrations expose configured, authenticated, "
        "last probe, tested operations and current failure; each has one permitted "
        "operation and one failure path."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
