"""Fixture-backed KCP dispatch shared by both transports."""

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEFS = json.loads((ROOT / "contracts/kcp-v0.schema.json").read_text(encoding="utf-8"))["$defs"]

ERROR_CODES = {
    "stale_revision": -32001,
    "snapshot_required": -32002,
    "not_authorized": -32003,
    "invalid": -32602,
}


def matches(value, rule):
    """Evaluate the schema keywords used by the KCP command definition."""
    if "$ref" in rule and not matches(value, DEFS[rule["$ref"].split("/")[-1]]):
        return False
    types = {"string": str, "integer": int, "object": dict}
    if "type" in rule and type(value) is not types[rule["type"]]:
        return False
    if "const" in rule and value != rule["const"]:
        return False
    if "enum" in rule and value not in rule["enum"]:
        return False
    if isinstance(value, str):
        if len(value) < rule.get("minLength", 0):
            return False
        if "pattern" in rule and not re.fullmatch(rule["pattern"], value):
            return False
    if type(value) is int and not rule.get("minimum", value) <= value <= rule.get("maximum", value):
        return False
    if isinstance(value, dict):
        if not all(key in value for key in rule.get("required", [])):
            return False
        if not all(matches(value[key], child) for key, child in rule.get("properties", {}).items()
                   if key in value):
            return False
    if "if" in rule and matches(value, rule["if"]) and not matches(value, rule["then"]):
        return False
    return all(matches(value, child) for child in rule.get("allOf", []))


def reject_constant(value):
    raise ValueError(f"Invalid JSON constant: {value}")


def error(kind, **data):
    return {"error": {"code": ERROR_CODES[kind], "message": kind, "data": {"kind": kind, **data}}}


class Scenario:
    def __init__(self, path):
        fixture = json.loads(path.read_text(encoding="utf-8"))
        self.revision = fixture["initial_rev"]
        self.initial_sequence = fixture["initial_seq"]
        self.steps = fixture["steps"]
        self.project = self.steps[0]["command"]["params"]["project_id"]
        self.retention = [
            (step["command"]["params"]["expected_rev"], step["retention_floor"])
            for step in self.steps if "retention_floor" in step
        ]
        operations = {}
        for step in self.steps:
            command = step["command"]
            kind = step["response"].get("error", {}).get("data", {}).get("kind")
            if command["method"] != "events.subscribe" and kind != "stale_revision":
                operations.setdefault(command["params"]["op_id"], step)
        self.pending = iter(operations.values())
        self.step = next(self.pending, None)
        self.outcomes = {}
        self.events = []
        self.subscribers = {}

    def dispatch(self, command, send):
        params = command["params"]
        method = command["method"]
        op_id = params["op_id"]
        if params["project_id"] != self.project:
            return error("not_authorized"), []
        if method == "events.subscribe":
            cursor = params["from_seq"]
            floor = max((floor for rev, floor in self.retention if rev <= self.revision),
                        default=self.initial_sequence)
            if cursor < floor:
                return error("snapshot_required"), []
            self.subscribers[send] = cursor
            return {"result": {}}, [event for event in self.events if event["seq"] > cursor]
        if op_id in self.outcomes:
            return self.outcomes[op_id], []
        if params["expected_rev"] != self.revision:
            outcome = error("stale_revision", current_rev=self.revision)
        elif self.step and method == self.step["command"]["method"]:
            step = self.step
            self.step = next(self.pending, None)
            outcome = {key: value for key, value in step["response"].items()
                       if key in ("result", "error")}
            committed = [
                dict(event, causation_op_id=op_id) for event in step.get("committed", [])
            ]
            if committed:
                self.revision = committed[-1]["rev"]
                self.events.extend(committed)
            self.outcomes[op_id] = outcome
            return outcome, committed
        else:
            outcome = error("invalid")
        self.outcomes[op_id] = outcome
        return outcome, []

    def receive(self, raw, send):
        try:
            command = json.loads(raw.decode("utf-8"), parse_constant=reject_constant)
        except (UnicodeError, ValueError, RecursionError):
            command = None
        request_id = command.get("id") if isinstance(command, dict) else None
        if not matches(command, DEFS["Command"]):
            outcome, events = error("invalid"), []
            method = None
        else:
            outcome, events = self.dispatch(command, send)
            method = command["method"]
        send({"jsonrpc": "2.0", "id": request_id if isinstance(request_id, str) else "", **outcome})
        if method == "events.subscribe":
            for event in events:
                send(event)
        else:
            for event in events:
                send(event)
                for subscriber, cursor in self.subscribers.items():
                    if subscriber != send and event["seq"] > cursor:
                        subscriber(event)
