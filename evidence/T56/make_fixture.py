#!/usr/bin/env python3
"""Generates activity-fixture.json: a kcp-mock scenario for T56 (run, steps, approval, rewind, fork)."""
import hashlib, json, sys
AT = "2026-12-06T00:00:00Z"
seq = 0; rev = 0; prev = ""
steps = []
def event(op, entity, kind, payload):
    global seq, rev, prev
    seq += 1; rev += 1
    e = {"seq": seq, "project_id": "demo", "entity": entity, "rev": rev, "kind": kind, "at": AT,
         "causation_op_id": op, "prev_hash": prev, "payload": payload}
    prev = hashlib.sha256(json.dumps(e, sort_keys=True).encode()).hexdigest()
    return e
def command(op, method, expected_rev, extra=None, events=()):
    params = {"op_id": op, "project_id": "demo", "expected_rev": expected_rev, "schema": "0.0"}
    params.update(extra or {})
    steps.append({"command": {"jsonrpc": "2.0", "id": op, "method": method, "params": params},
                  "response": {"jsonrpc": "2.0", "id": op, "result": {"rev": rev}},
                  "committed": list(events)})
r0 = rev
ev = [event("act-1", "task-1", "run.started", {"run": "run-1", "task": "task-1", "state": "running"}),
      event("act-1", "task-1", "step.started", {"run": "run-1", "step": "s1", "title": "Plan", "provider": "claude", "model": "opus"}),
      event("act-1", "task-1", "step.completed", {"run": "run-1", "step": "s1", "tokens": 1200, "quota_share": 0.04, "duration_ms": 900, "tree_hash": "tree-s1"}),
      event("act-1", "task-1", "step.started", {"run": "run-1", "step": "s2", "title": "Implement", "provider": "codex", "model": "gpt", "deps": ["s1"]}),
      event("act-1", "task-1", "approval.requested", {"run": "run-1", "step": "s2", "approval_id": "ap-1", "summary": "Write to src/lib.rs"})]
command("act-1", "run.start", r0, events=ev)
r1 = rev
ev = [event("act-2", "task-1", "approval.answered", {"approval_id": "ap-1", "decision": "approve"}),
      event("act-2", "task-1", "step.reworked", {"run": "run-1", "step": "s2", "rework": 1}),
      event("act-2", "task-1", "step.completed", {"run": "run-1", "step": "s2", "tokens": 3400, "quota_share": 0.11, "duration_ms": 2100, "tree_hash": "tree-s2"})]
command("act-2", "approval.answer", r1, {"step": "s2", "payload": {"approval_id": "ap-1", "decision": "approve"}}, ev)
r2 = rev
ev = [event("act-3", "task-1", "run.rewound", {"run": "run-1", "step": "s1", "expected_tree_hash": "tree-s1", "tree_hash": "tree-s1"})]
command("act-3", "run.rewind", r2, {"step": "s1", "payload": {"run": "run-1"}}, ev)
r3 = rev
ev = [event("act-4", "task-1", "run.forked", {"run": "run-2", "task": "task-1", "parent_run": "run-1", "from_step": "s1", "state": "running"}),
      event("act-4", "task-1", "step.started", {"run": "run-2", "step": "s2", "title": "Implement", "provider": "claude", "model": "sonnet", "deps": ["s1"]})]
command("act-4", "run.fork", r3, {"step": "s1", "changes": {"provider": "claude", "model": "sonnet"}, "payload": {"run": "run-1"}}, ev)
json.dump({"initial_rev": 0, "initial_seq": 0, "steps": steps}, open(sys.argv[1], "w"), ensure_ascii=False, indent=1)
