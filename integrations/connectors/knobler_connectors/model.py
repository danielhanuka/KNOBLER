"""Persistent integration state shared by every activated connector."""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime, timezone
import re
from typing import Any, Callable, Optional

SCHEMA_VERSION = 1
AUTH_STATUSES = {"not_required", "authenticated", "unauthenticated", "failed"}
DECISIONS = {"permitted", "denied"}
OUTCOMES = {"succeeded", "failed"}
_ID_PATTERN = re.compile(r"^[a-z0-9][a-z0-9-]{0,63}$")


class ConnectorError(Exception):
    """An expected, safe-to-record connector failure."""

    def __init__(self, code: str, message: str):
        super().__init__(message)
        self.code = code
        self.message = message
        self.decision = "permitted"


class OperationDenied(ConnectorError):
    """An operation rejected before the connector performs it."""

    def __init__(self, code: str, message: str):
        super().__init__(code, message)
        self.decision = "denied"


def validate_integration_id(integration_id: str) -> None:
    if not isinstance(integration_id, str) or not _ID_PATTERN.fullmatch(integration_id):
        raise ValueError(
            "integration id must be 1-64 lowercase letters, digits or hyphens, "
            "starting with a letter or digit"
        )


def timestamp(clock: Optional[Callable[[], datetime]] = None) -> str:
    value = clock() if clock is not None else datetime.now(timezone.utc)
    if value.tzinfo is None:
        raise ValueError("connector clock must return a timezone-aware datetime")
    value = value.astimezone(timezone.utc)
    return value.isoformat(timespec="milliseconds").replace("+00:00", "Z")


def _required_mapping(value: Any, name: str) -> dict[str, Any]:
    if not isinstance(value, dict):
        raise ValueError(f"{name} must be an object")
    return value


def _string(value: Any, name: str) -> str:
    if not isinstance(value, str) or not value:
        raise ValueError(f"{name} must be a non-empty string")
    return value


@dataclass(frozen=True)
class Failure:
    code: str
    message: str
    operation: str
    failed_at: str

    def to_dict(self) -> dict[str, str]:
        return {
            "code": self.code,
            "message": self.message,
            "operation": self.operation,
            "failed_at": self.failed_at,
        }

    @classmethod
    def from_dict(cls, value: Any) -> "Failure":
        value = _required_mapping(value, "failure")
        return cls(
            code=_string(value.get("code"), "failure.code"),
            message=_string(value.get("message"), "failure.message"),
            operation=_string(value.get("operation"), "failure.operation"),
            failed_at=_string(value.get("failed_at"), "failure.failed_at"),
        )


@dataclass(frozen=True)
class Probe:
    status: str
    probed_at: str
    detail: str
    failure: Optional[Failure] = None

    def __post_init__(self) -> None:
        if self.status not in OUTCOMES:
            raise ValueError("probe status must be succeeded or failed")
        _string(self.probed_at, "probe.probed_at")
        _string(self.detail, "probe.detail")
        if self.status == "failed" and self.failure is None:
            raise ValueError("a failed probe must include its failure")
        if self.status == "succeeded" and self.failure is not None:
            raise ValueError("a successful probe cannot include a failure")

    def to_dict(self) -> dict[str, Any]:
        value: dict[str, Any] = {
            "status": self.status,
            "probed_at": self.probed_at,
            "detail": self.detail,
            "failure": self.failure.to_dict() if self.failure else None,
        }
        return value

    @classmethod
    def from_dict(cls, value: Any) -> "Probe":
        value = _required_mapping(value, "last_probe")
        failure = value.get("failure")
        return cls(
            status=_string(value.get("status"), "last_probe.status"),
            probed_at=_string(value.get("probed_at"), "last_probe.probed_at"),
            detail=_string(value.get("detail"), "last_probe.detail"),
            failure=Failure.from_dict(failure) if failure is not None else None,
        )


@dataclass(frozen=True)
class OperationTest:
    operation: str
    decision: str
    status: str
    tested_at: str
    detail: str
    failure: Optional[Failure] = None

    def __post_init__(self) -> None:
        _string(self.operation, "tested_operation.operation")
        if self.decision not in DECISIONS:
            raise ValueError("operation decision must be permitted or denied")
        if self.status not in OUTCOMES:
            raise ValueError("operation status must be succeeded or failed")
        _string(self.tested_at, "tested_operation.tested_at")
        _string(self.detail, "tested_operation.detail")
        if self.status == "failed" and self.failure is None:
            raise ValueError("a failed operation must include its failure")
        if self.status == "succeeded":
            if self.decision != "permitted" or self.failure is not None:
                raise ValueError("a successful operation must be permitted and have no failure")

    def to_dict(self) -> dict[str, Any]:
        return {
            "operation": self.operation,
            "decision": self.decision,
            "status": self.status,
            "tested_at": self.tested_at,
            "detail": self.detail,
            "failure": self.failure.to_dict() if self.failure else None,
        }

    @classmethod
    def from_dict(cls, value: Any) -> "OperationTest":
        value = _required_mapping(value, "tested_operation")
        failure = value.get("failure")
        return cls(
            operation=_string(value.get("operation"), "tested_operation.operation"),
            decision=_string(value.get("decision"), "tested_operation.decision"),
            status=_string(value.get("status"), "tested_operation.status"),
            tested_at=_string(value.get("tested_at"), "tested_operation.tested_at"),
            detail=_string(value.get("detail"), "tested_operation.detail"),
            failure=Failure.from_dict(failure) if failure is not None else None,
        )


@dataclass
class IntegrationState:
    integration_id: str
    kind: str
    activated: bool
    configured: bool
    authenticated: bool
    auth_status: str
    last_probe: Optional[Probe] = None
    tested_operations: list[OperationTest] = field(default_factory=list)
    current_failure: Optional[Failure] = None

    def __post_init__(self) -> None:
        validate_integration_id(self.integration_id)
        _string(self.kind, "state.kind")
        for name in ("activated", "configured", "authenticated"):
            if not isinstance(getattr(self, name), bool):
                raise ValueError(f"state.{name} must be a boolean")
        if self.activated and not self.configured:
            raise ValueError("an activated integration must be configured")
        if self.auth_status not in AUTH_STATUSES:
            raise ValueError("invalid authentication status")
        if self.authenticated and self.auth_status not in {"not_required", "authenticated"}:
            raise ValueError("authenticated=true conflicts with auth_status")
        if not self.authenticated and self.auth_status in {"not_required", "authenticated"}:
            raise ValueError("authenticated=false conflicts with auth_status")
        if not isinstance(self.tested_operations, list) or not all(
            isinstance(item, OperationTest) for item in self.tested_operations
        ):
            raise ValueError("state.tested_operations must contain operation records")
        if self.last_probe is not None and not isinstance(self.last_probe, Probe):
            raise ValueError("state.last_probe must be a probe record or null")
        if self.current_failure is not None and not isinstance(self.current_failure, Failure):
            raise ValueError("state.current_failure must be a failure record or null")

    @classmethod
    def activated_without_credentials(cls, integration_id: str, kind: str) -> "IntegrationState":
        """Local transports are auth-ready without claiming an external identity."""
        return cls(
            integration_id=integration_id,
            kind=kind,
            activated=True,
            configured=True,
            authenticated=True,
            auth_status="not_required",
        )

    def record_probe_success(self, detail: str, at: str) -> None:
        self.last_probe = Probe(status="succeeded", probed_at=at, detail=detail)
        self.current_failure = None

    def record_probe_failure(self, error: ConnectorError, at: str) -> None:
        failure = Failure(error.code, error.message, "probe", at)
        self.last_probe = Probe(
            status="failed",
            probed_at=at,
            detail=error.message,
            failure=failure,
        )
        self.current_failure = failure

    def record_operation_success(self, operation: str, detail: str, at: str) -> None:
        self.tested_operations.append(
            OperationTest(
                operation=operation,
                decision="permitted",
                status="succeeded",
                tested_at=at,
                detail=detail,
            )
        )
        self.current_failure = None

    def record_operation_failure(
        self, operation: str, error: ConnectorError, at: str
    ) -> None:
        failure = Failure(error.code, error.message, operation, at)
        self.tested_operations.append(
            OperationTest(
                operation=operation,
                decision=error.decision,
                status="failed",
                tested_at=at,
                detail=error.message,
                failure=failure,
            )
        )
        self.current_failure = failure

    def to_dict(self) -> dict[str, Any]:
        return {
            "integration_id": self.integration_id,
            "kind": self.kind,
            "activated": self.activated,
            "configured": self.configured,
            "authenticated": self.authenticated,
            "auth_status": self.auth_status,
            "last_probe": self.last_probe.to_dict() if self.last_probe else None,
            "tested_operations": [item.to_dict() for item in self.tested_operations],
            "current_failure": self.current_failure.to_dict() if self.current_failure else None,
        }

    @classmethod
    def from_dict(cls, value: Any) -> "IntegrationState":
        value = _required_mapping(value, "state")
        required = {
            "integration_id",
            "kind",
            "activated",
            "configured",
            "authenticated",
            "auth_status",
            "last_probe",
            "tested_operations",
            "current_failure",
        }
        missing = sorted(required.difference(value))
        if missing:
            raise ValueError(f"state is missing required fields: {', '.join(missing)}")
        probe = value["last_probe"]
        failure = value["current_failure"]
        operations = value["tested_operations"]
        if not isinstance(operations, list):
            raise ValueError("state.tested_operations must be an array")
        return cls(
            integration_id=value["integration_id"],
            kind=value["kind"],
            activated=value["activated"],
            configured=value["configured"],
            authenticated=value["authenticated"],
            auth_status=value["auth_status"],
            last_probe=Probe.from_dict(probe) if probe is not None else None,
            tested_operations=[OperationTest.from_dict(item) for item in operations],
            current_failure=Failure.from_dict(failure) if failure is not None else None,
        )
