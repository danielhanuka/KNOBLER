#!/usr/bin/env python3
"""Independent external MCP tool server fixture (Python stdlib only).

Used to verify KNOBLER's MCP client (`knobler-mcp-client` / `McpClient`) against
a real non-Rust peer across:
  - `--mode 2026-07-28`: stateless MCP 2.0 (`server/discover` + `_meta`)
  - `--mode 2025-11-25`: stateful stdio (`initialize` + `notifications/initialized`)
  - `--mode unpinned`: rogue peer advertising an unpinned revision (`2024-11-05`)
"""

import argparse
import json
import sys

META_PROTOCOL_VERSION = "io.modelcontextprotocol/protocolVersion"
META_SERVER_INFO = "io.modelcontextprotocol/serverInfo"

TOOLS = [
    {
        "name": "fixture.echo",
        "description": "Echo back a UTF-8 message verbatim.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "message": {"type": "string", "description": "Text to echo."}
            },
            "required": ["message"],
            "additionalProperties": False,
        },
        "annotations": {
            "readOnlyHint": True,
            "destructiveHint": False,
            "idempotentHint": True,
            "openWorldHint": False,
        },
    },
    {
        "name": "fixture.add",
        "description": "Add two integers.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "a": {"type": "integer", "description": "Left operand."},
                "b": {"type": "integer", "description": "Right operand."},
            },
            "required": ["a", "b"],
            "additionalProperties": False,
        },
    },
]


def respond(req_id, result=None, error=None):
    payload = {"jsonrpc": "2.0", "id": req_id}
    if error is not None:
        payload["error"] = error
    else:
        payload["result"] = result
    sys.stdout.write(json.dumps(payload, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--mode",
        choices=["2026-07-28", "2025-11-25", "unpinned"],
        default="2026-07-28",
    )
    args = parser.parse_args()

    initialized = False
    for raw_line in sys.stdin:
        line = raw_line.strip()
        if not line:
            continue
        try:
            msg = json.loads(line)
        except json.JSONDecodeError as exc:
            respond(None, error={"code": -32700, "message": f"parse error: {exc}"})
            continue

        req_id = msg.get("id")
        method = msg.get("method")
        params = msg.get("params") or {}

        if method == "notifications/initialized":
            initialized = True
            continue

        if method == "server/discover":
            if args.mode == "2025-11-25":
                respond(req_id, error={"code": -32601, "message": "Method not found"})
                continue
            offered = ["2026-07-28"] if args.mode == "2026-07-28" else ["2024-11-05"]
            respond(
                req_id,
                result={
                    "resultType": "complete",
                    "supportedVersions": offered,
                    "capabilities": {"tools": {"listChanged": False}},
                    "_meta": {
                        META_SERVER_INFO: {
                            "name": "python-fixture-mcp",
                            "version": "1.0.0",
                        }
                    },
                    "ttlMs": 60000,
                    "cacheScope": "private",
                },
            )
            continue

        if method == "initialize":
            version = "2025-11-25" if args.mode != "unpinned" else "2024-11-05"
            initialized = True
            respond(
                req_id,
                result={
                    "protocolVersion": version,
                    "capabilities": {"tools": {"listChanged": False}},
                    "serverInfo": {"name": "python-fixture-mcp", "version": "1.0.0"},
                },
            )
            continue

        if method == "ping":
            respond(req_id, result={})
            continue

        if method == "tools/list":
            if args.mode == "2025-11-25" and not initialized:
                respond(req_id, error={"code": -32002, "message": "not initialized"})
                continue
            if args.mode == "2026-07-28":
                meta = params.get("_meta") or {}
                if meta.get(META_PROTOCOL_VERSION) != "2026-07-28":
                    respond(req_id, error={"code": -32022, "message": "unsupported version"})
                    continue
            respond(req_id, result={"tools": TOOLS})
            continue

        if method == "tools/call":
            name = params.get("name")
            arguments = params.get("arguments") or {}
            if name == "fixture.echo":
                msg_text = str(arguments.get("message", ""))
                respond(
                    req_id,
                    result={
                        "content": [{"type": "text", "text": msg_text}],
                        "isError": False,
                    },
                )
            elif name == "fixture.add":
                total = int(arguments.get("a", 0)) + int(arguments.get("b", 0))
                respond(
                    req_id,
                    result={
                        "content": [{"type": "text", "text": str(total)}],
                        "isError": False,
                    },
                )
            else:
                respond(req_id, error={"code": -32602, "message": f"unknown tool {name}"})
            continue

        respond(req_id, error={"code": -32601, "message": f"unknown method {method}"})


if __name__ == "__main__":
    main()
