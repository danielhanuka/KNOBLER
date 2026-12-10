#!/usr/bin/env python3
"""Development CLI for configuring and inspecting KNOBLER connectors."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))

from knobler_connectors import ConnectorService  # noqa: E402


def _json_object(value: str, label: str) -> dict:
    try:
        parsed = json.loads(value)
    except json.JSONDecodeError as error:
        raise ValueError(f"{label} is not valid JSON: {error.msg}") from None
    if not isinstance(parsed, dict):
        raise ValueError(f"{label} must be a JSON object")
    return parsed


def _json_command(value: str) -> list[str]:
    try:
        parsed = json.loads(value)
    except json.JSONDecodeError as error:
        raise ValueError(f"command is not valid JSON: {error.msg}") from None
    if not isinstance(parsed, list) or not all(isinstance(part, str) for part in parsed):
        raise ValueError("command must be a JSON array of strings")
    return parsed


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--state-dir", required=True, help="Directory for connector state JSON")
    commands = parser.add_subparsers(dest="action", required=True)

    filesystem = commands.add_parser("configure-filesystem")
    filesystem.add_argument("integration_id")
    filesystem.add_argument("root")
    filesystem.add_argument("--max-bytes", type=int, default=65536)

    mcp = commands.add_parser("configure-mcp")
    mcp.add_argument("integration_id")
    mcp.add_argument(
        "--command",
        dest="mcp_command",
        required=True,
        help="MCP command as a JSON array; never a shell string",
    )
    mcp.add_argument("--allowed-tool", action="append", default=[])
    mcp.add_argument("--timeout-seconds", type=float, default=5.0)

    show = commands.add_parser("show")
    show.add_argument("integration_id", nargs="?")

    probe = commands.add_parser("probe")
    probe.add_argument("integration_id")

    execute = commands.add_parser("execute")
    execute.add_argument("integration_id")
    execute.add_argument("operation")
    execute.add_argument("--arguments", default="{}", help="Operation arguments as a JSON object")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    service = ConnectorService(args.state_dir)
    try:
        if args.action == "configure-filesystem":
            state = service.configure_filesystem(args.integration_id, args.root, args.max_bytes)
            result = {"ok": True, "state": state}
        elif args.action == "configure-mcp":
            state = service.configure_mcp(
                args.integration_id,
                _json_command(args.mcp_command),
                args.allowed_tool,
                args.timeout_seconds,
            )
            result = {"ok": True, "state": state}
        elif args.action == "show":
            result = {"integrations": service.show(args.integration_id)}
        elif args.action == "probe":
            result = service.probe(args.integration_id)
        elif args.action == "execute":
            result = service.execute(
                args.integration_id,
                args.operation,
                _json_object(args.arguments, "operation arguments"),
            )
        else:
            raise AssertionError(f"unhandled action {args.action}")
    except (ValueError, OSError) as error:
        print(json.dumps({"ok": False, "error": str(error)}, ensure_ascii=False), file=sys.stderr)
        return 2
    print(json.dumps(result, ensure_ascii=False, indent=2, sort_keys=True))
    return 0 if result.get("ok", True) else 1


if __name__ == "__main__":
    raise SystemExit(main())
