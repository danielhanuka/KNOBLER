"""Configuration, probing, execution and state transitions for connectors."""

from __future__ import annotations

from datetime import datetime
import os
from pathlib import Path
from typing import Any, Callable, Optional, Sequence

from .filesystem import FilesystemConnector
from .mcp import McpConnector
from .model import ConnectorError, IntegrationState, timestamp, validate_integration_id
from .store import StateStore


class ConnectorService:
    def __init__(
        self,
        state_directory: os.PathLike[str] | str,
        clock: Optional[Callable[[], datetime]] = None,
    ):
        self.store = StateStore(state_directory)
        self.clock = clock

    def _now(self) -> str:
        return timestamp(self.clock)

    @staticmethod
    def _arguments(arguments: Any) -> dict[str, Any]:
        if arguments is None:
            return {}
        if not isinstance(arguments, dict):
            raise ValueError("operation arguments must be an object")
        return arguments

    def configure_filesystem(
        self, integration_id: str, root: os.PathLike[str] | str, max_bytes: int = 65536
    ) -> dict[str, Any]:
        validate_integration_id(integration_id)
        if not str(root).strip():
            raise ValueError("filesystem root must not be empty")
        try:
            resolved_root = str(Path(root).expanduser().resolve(strict=False))
        except RuntimeError:
            raise ValueError("filesystem root contains a symlink loop") from None
        config = {
            "kind": FilesystemConnector.kind,
            "root": resolved_root,
            "max_bytes": max_bytes,
        }
        FilesystemConnector(config)
        state = IntegrationState.activated_without_credentials(
            integration_id, FilesystemConnector.kind
        )
        self.store.save(config, state)
        return state.to_dict()

    def configure_mcp(
        self,
        integration_id: str,
        command: Sequence[str],
        allowed_tools: Sequence[str] = (),
        timeout_seconds: float = 5.0,
    ) -> dict[str, Any]:
        validate_integration_id(integration_id)
        if isinstance(command, (str, bytes)) or isinstance(allowed_tools, (str, bytes)):
            raise ValueError("MCP command and allowed_tools must be sequences, not strings")
        config = {
            "kind": McpConnector.kind,
            "command": list(command),
            "allowed_tools": list(allowed_tools),
            "timeout_seconds": timeout_seconds,
        }
        McpConnector(config)
        state = IntegrationState.activated_without_credentials(integration_id, McpConnector.kind)
        self.store.save(config, state)
        return state.to_dict()

    def _load(self, integration_id: str):
        config, state = self.store.load(integration_id)
        if not state.activated or not state.configured:
            raise ValueError(f"integration is not activated and configured: {integration_id}")
        if not state.authenticated:
            raise ValueError(f"integration is not authenticated: {integration_id}")
        if state.kind == FilesystemConnector.kind:
            connector = FilesystemConnector(config)
        elif state.kind == McpConnector.kind:
            connector = McpConnector(config)
        else:
            raise ValueError(f"unsupported connector kind: {state.kind}")
        return config, state, connector

    def show(self, integration_id: Optional[str] = None) -> list[dict[str, Any]]:
        ids = [integration_id] if integration_id is not None else self.store.list_ids()
        return [self.store.load(item)[1].to_dict() for item in ids]

    def probe(self, integration_id: str) -> dict[str, Any]:
        _config, state, connector = self._load(integration_id)
        try:
            detail = connector.probe()
        except ConnectorError as error:
            state.record_probe_failure(error, self._now())
            self.store.save(_config, state)
            return {
                "ok": False,
                "failure": state.current_failure.to_dict(),
                "state": state.to_dict(),
            }
        state.record_probe_success(detail, self._now())
        self.store.save(_config, state)
        return {"ok": True, "state": state.to_dict()}

    def execute(
        self, integration_id: str, operation: str, arguments: Optional[dict[str, Any]] = None
    ) -> dict[str, Any]:
        arguments = self._arguments(arguments)
        if not isinstance(operation, str) or not operation.strip():
            raise ValueError("operation must be a non-empty string")
        config, state, connector = self._load(integration_id)
        try:
            result, detail = connector.execute(operation, arguments)
        except ConnectorError as error:
            state.record_operation_failure(operation, error, self._now())
            self.store.save(config, state)
            return {
                "ok": False,
                "operation": operation,
                "decision": error.decision,
                "failure": state.current_failure.to_dict(),
                "state": state.to_dict(),
            }
        state.record_operation_success(operation, detail, self._now())
        self.store.save(config, state)
        return {
            "ok": True,
            "operation": operation,
            "decision": "permitted",
            "result": result,
            "state": state.to_dict(),
        }
