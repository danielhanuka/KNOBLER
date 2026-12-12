import KnoblerKit

@main
struct ActivityProbe {
    static func main() {
        func event(_ seq: UInt64, _ entity: String, _ kind: String, _ payload: JSONObject) -> Event {
            Event(seq: seq, project_id: "p", entity: entity, rev: seq, kind: kind,
                  at: "2026-12-10T17:00:00Z", causation_op_id: "op-\(seq)",
                  prev_hash: String(repeating: "0", count: 64), payload: payload)
        }
        let plan: JSONObject = ["steps": .array([.object(["id": .string("S1")])])]
        let base = [
            event(1, "plan-1", "plan.proposed", plan),
            event(2, "run-1", "run.started", ["state": .string("running")]),
            event(3, "plan-1/S1", "step.started", ["plan_id": .string("plan-1"), "step": .string("S1")])
        ]
        for (label, last) in [
            ("completion", event(4, "run-1", "run.completed", ["state": .string("done")])),
            ("new proposal", event(4, "plan-1", "plan.proposed", plan))
        ] {
            print(label, ActivityProjection(journal: base + [last]).runs.map { "\($0.id):\($0.state)" })
        }
    }
}
