"""Pinned MCP 2026-07-28 stdio connector with bounded child lifetime."""

from __future__ import annotations

import json
import os
import signal
import select
import subprocess
import time
from typing import Any

from .model import ConnectorError, OperationDenied

PINNED_PROTOCOL = "2026-07-28"
META_PROTOCOL_VERSION = "io.modelcontextprotocol/protocolVersion"
META_CLIENT_INFO = "io.modelcontextprotocol/clientInfo"
META_CLIENT_CAPABILITIES = "io.modelcontextprotocol/clientCapabilities"


class McpConnector:
    kind = "mcp"

    def __init__(self, config: dict[str, Any]):
        command = config.get("command")
        allowed_tools = config.get("allowed_tools")
        timeout = config.get("timeout_seconds", 5.0)
        if (
            not isinstance(command, list)
            or not command
            or not all(isinstance(part, str) and part for part in command)
        ):
            raise ValueError("MCP command must be a non-empty array of non-empty strings")
        if (
            not isinstance(allowed_tools, list)
            or not all(isinstance(name, str) and name for name in allowed_tools)
        ):
            raise ValueError("MCP allowed_tools must be an array of non-empty strings")
        if len(set(allowed_tools)) != len(allowed_tools):
            raise ValueError("MCP allowed_tools cannot contain duplicates")
        if isinstance(timeout, bool) or not isinstance(timeout, (int, float)):
            raise ValueError("MCP timeout_seconds must be numeric")
        if not 0.1 <= float(timeout) <= 30.0:
            raise ValueError("MCP timeout_seconds must be between 0.1 and 30")
        self.command = list(command)
        self.allowed_tools = frozenset(allowed_tools)
        self.timeout = float(timeout)

    @staticmethod
    def _meta() -> dict[str, Any]:
        return {
            META_PROTOCOL_VERSION: PINNED_PROTOCOL,
            META_CLIENT_INFO: {"name": "knobler-connectors", "version": "1.0.0"},
            META_CLIENT_CAPABILITIES: {},
        }

    @staticmethod
    def _kill_process_group(process: subprocess.Popen[bytes]) -> None:
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            try:
                process.kill()
            except ProcessLookupError:
                pass

    @staticmethod
    def _send(process: subprocess.Popen[bytes], request: dict[str, Any]) -> None:
        line = json.dumps(request, ensure_ascii=False, separators=(",", ":")) + "\n"
        try:
            assert process.stdin is not None
            process.stdin.write(line.encode("utf-8"))
            process.stdin.flush()
        except (OSError, ValueError):
            raise ConnectorError("transport_failed", "MCP stdio transport failed") from None

    @staticmethod
    def _read_response(
        process: subprocess.Popen[bytes], buffer: bytearray, deadline: float, expected_id: int
    ) -> dict[str, Any]:
        """Read one newline-delimited JSON-RPC response before the deadline."""
        assert process.stdout is not None
        fd = process.stdout.fileno()
        while b"\n" not in buffer:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise ConnectorError("timeout", "MCP peer exceeded its configured time limit")
            try:
                ready, _, _ = select.select([fd], [], [], remaining)
                if not ready:
                    continue
                chunk = os.read(fd, 65536)
            except OSError:
                raise ConnectorError("transport_failed", "MCP stdio transport failed") from None
            if not chunk:
                code = process.poll()
                raise ConnectorError(
                    "peer_exited",
                    "MCP peer closed its output before responding"
                    if code is None
                    else f"MCP peer exited with status {code}",
                )
            buffer.extend(chunk)
        raw, _, rest = bytes(buffer).partition(b"\n")
        buffer[:] = rest
        try:
            response = json.loads(raw.decode("utf-8"))
            if not isinstance(response, dict) or response.get("jsonrpc") != "2.0":
                raise ValueError("not a JSON-RPC response")
            response_id = response.get("id")
            if isinstance(response_id, bool) or response_id != expected_id:
                raise ValueError("unexpected response id")
        except (UnicodeDecodeError, ValueError):
            raise ConnectorError("protocol_error", "MCP peer returned malformed JSON-RPC") from None
        return response

    @staticmethod
    def _error(response: dict[str, Any]) -> ConnectorError | None:
        if "error" not in response:
            return None
        error = response["error"]
        code = error.get("code") if isinstance(error, dict) else None
        if isinstance(code, bool) or not isinstance(code, int):
            return ConnectorError("protocol_error", "MCP peer returned a malformed error object")
        return ConnectorError("mcp_remote_error", f"MCP peer returned error {code}")

    def _session(self, operation_request: dict[str, Any]) -> dict[str, Any]:
        """Verify the pinned protocol first; only then send the operation."""
        discover = {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "server/discover",
            "params": {"_meta": self._meta()},
        }
        operation_request["id"] = 2
        try:
            process = subprocess.Popen(
                self.command,
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
        except (OSError, ValueError) as error:
            raise ConnectorError("process_start_failed", "Could not start the configured MCP peer") from error
        deadline = time.monotonic() + self.timeout
        buffer = bytearray()
        try:
            self._send(process, discover)
            discovery = self._read_response(process, buffer, deadline, 1)
            error = self._error(discovery)
            if error:
                raise error
            result = discovery.get("result")
            supported = result.get("supportedVersions") if isinstance(result, dict) else None
            if not isinstance(supported, list) or PINNED_PROTOCOL not in supported:
                raise ConnectorError(
                    "unsupported_protocol",
                    f"MCP peer does not support pinned protocol {PINNED_PROTOCOL}",
                )
            self._send(process, operation_request)
            return self._read_response(process, buffer, deadline, 2)
        finally:
            self._kill_process_group(process)
            for pipe in (process.stdin, process.stdout):
                try:
                    if pipe:
                        pipe.close()
                except OSError:
                    pass
            process.wait()

    def _list_request(self) -> dict[str, Any]:
        return {
            "jsonrpc": "2.0",
            "method": "tools/list",
            "params": {"_meta": self._meta()},
        }

    def probe(self) -> str:
        response = self._session(self._list_request())
        error = self._error(response)
        if error:
            raise error
        result = response.get("result")
        tools = result.get("tools") if isinstance(result, dict) else None
        if not isinstance(tools, list):
            raise ConnectorError("protocol_error", "MCP tools/list response has no tools array")
        return f"MCP protocol {PINNED_PROTOCOL} verified; peer advertised {len(tools)} tools"

    def execute(self, operation: str, arguments: dict[str, Any]) -> tuple[dict[str, Any], str]:
        if operation == "list_tools":
            request = self._list_request()
        elif operation == "call_tool":
            name = arguments.get("name")
            tool_arguments = arguments.get("arguments", {})
            if not isinstance(name, str) or not name:
                raise ConnectorError("invalid_tool_name", "call_tool requires a non-empty tool name")
            if name not in self.allowed_tools:
                raise OperationDenied("tool_not_allowed", f"MCP tool is not allowlisted: {name}")
            if not isinstance(tool_arguments, dict):
                raise ConnectorError("invalid_arguments", "MCP tool arguments must be an object")
            request = {
                "jsonrpc": "2.0",
                "method": "tools/call",
                "params": {
                    "name": name,
                    "arguments": tool_arguments,
                    "_meta": self._meta(),
                },
            }
        else:
            raise OperationDenied("unsupported_operation", f"Unsupported MCP operation: {operation}")

        response = self._session(request)
        error = self._error(response)
        if error:
            raise error
        result = response.get("result")
        if not isinstance(result, dict):
            raise ConnectorError("protocol_error", "MCP operation response has no result object")

        provenance = {"transport": "mcp_stdio", "protocol_version": PINNED_PROTOCOL}
        if operation == "list_tools":
            tools = result.get("tools")
            if not isinstance(tools, list):
                raise ConnectorError("protocol_error", "MCP tools/list response has no tools array")
            names = [tool.get("name") for tool in tools if isinstance(tool, dict)]
            if len(names) != len(tools) or not all(isinstance(name, str) for name in names):
                raise ConnectorError("protocol_error", "MCP tools/list returned an invalid tool entry")
            value = {"tools": names, "tainted": True, "provenance": provenance}
            return value, f"Listed {len(names)} MCP tools"

        if result.get("isError") is True:
            raise ConnectorError("mcp_tool_error", "MCP tool reported an execution failure")
        name = arguments["name"]
        provenance["tool"] = name
        value = {"content": result.get("content", []), "tainted": True, "provenance": provenance}
        return value, f"MCP tool {name} completed successfully"
