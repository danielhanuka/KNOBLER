"""Atomic JSON persistence for connector configuration and public state."""

from __future__ import annotations

import json
import os
from pathlib import Path
import tempfile
from typing import Any

from .model import IntegrationState, SCHEMA_VERSION, validate_integration_id


class StateStore:
    def __init__(self, directory: os.PathLike[str] | str):
        self.directory = Path(directory)

    def _path(self, integration_id: str) -> Path:
        validate_integration_id(integration_id)
        return self.directory / f"{integration_id}.json"

    def save(self, config: dict[str, Any], state: IntegrationState) -> None:
        self.directory.mkdir(parents=True, exist_ok=True, mode=0o700)
        path = self._path(state.integration_id)
        record = {
            "schema_version": SCHEMA_VERSION,
            "config": config,
            "state": state.to_dict(),
        }
        payload = json.dumps(record, ensure_ascii=False, indent=2, sort_keys=True) + "\n"
        descriptor, temporary_name = tempfile.mkstemp(
            prefix=f".{state.integration_id}.", suffix=".tmp", dir=self.directory
        )
        temporary = Path(temporary_name)
        try:
            with os.fdopen(descriptor, "w", encoding="utf-8") as handle:
                os.chmod(temporary, 0o600)
                handle.write(payload)
                handle.flush()
                os.fsync(handle.fileno())
            os.replace(temporary, path)
        finally:
            if temporary.exists():
                temporary.unlink()

    def load(self, integration_id: str) -> tuple[dict[str, Any], IntegrationState]:
        path = self._path(integration_id)
        try:
            with open(path, encoding="utf-8") as handle:
                record = json.load(handle)
        except FileNotFoundError:
            raise ValueError(f"unknown integration: {integration_id}") from None
        except json.JSONDecodeError as error:
            raise ValueError(f"invalid state JSON for {integration_id}: {error.msg}") from None
        if not isinstance(record, dict) or isinstance(record.get("schema_version"), bool) or record.get("schema_version") != SCHEMA_VERSION:
            raise ValueError(f"unsupported state schema for {integration_id}")
        config = record.get("config")
        if not isinstance(config, dict):
            raise ValueError("connector config must be an object")
        state = IntegrationState.from_dict(record.get("state"))
        if state.integration_id != integration_id:
            raise ValueError("state integration id does not match its filename")
        if config.get("kind") != state.kind:
            raise ValueError("connector config and state kinds differ")
        return config, state

    def list_ids(self) -> list[str]:
        if not self.directory.exists():
            return []
        return sorted(path.stem for path in self.directory.glob("*.json") if path.is_file())
