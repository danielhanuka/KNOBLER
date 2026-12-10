use knobler_proto::*;
use std::collections::BTreeMap;

const GOLDEN: &str = include_str!("../../../fixtures/contracts/golden.json");
const SCENARIO: &str = include_str!("../../../fixtures/contracts/run-replay.json");

fn fixture<T: Wire>(value: &Value) {
    let encoded = T::decode(value).unwrap().encode().to_json();
    assert_eq!(&Value::parse(&encoded).unwrap(), value);
}

#[test]
fn golden_contracts() {
    let Value::Array(entries) = Value::parse(GOLDEN).unwrap() else {
        panic!("expected a fixture array");
    };
    for entry in entries {
        let row = entry.as_object().unwrap();
        let value = &row["value"];
        match String::decode(&row["type"]).unwrap().as_str() {
            "Command" => fixture::<Command>(value),
            "Event" => fixture::<Event>(value),
            "SuccessResponse" => fixture::<SuccessResponse>(value),
            "ErrorResponse" => fixture::<ErrorResponse>(value),
            "ProviderCapabilities" => fixture::<ProviderCapabilities>(value),
            "ProviderAdapter" => fixture::<ProviderAdapter>(value),
            "ProviderEvent" => fixture::<ProviderEvent>(value),
            "SandboxProvider" => fixture::<SandboxProvider>(value),
            "PolicyDecision" => fixture::<PolicyDecision>(value),
            "Gate" => fixture::<Gate>(value),
            "GateResult" => fixture::<GateResult>(value),
            kind => panic!("unknown fixture type {kind}"),
        }
    }
}

#[test]
fn additive_optional_properties() {
    let value = Value::parse(
        r#"{"jsonrpc":"2.0","id":"x","method":"run.start","extra":true,"params":{"schema":"0.1","op_id":"op","project_id":"p","expected_rev":0,"extra":null}}"#,
    )
    .unwrap();
    let command = Command::decode(&value).unwrap();
    assert_eq!(command.params.schema, "0.1");
    assert!(!command.encode().as_object().unwrap().contains_key("extra"));
}

fn response(id: &str, field: &str, payload: Value) -> Value {
    Value::Object(Object::from([
        ("jsonrpc".into(), "2.0".to_string().encode()),
        ("id".into(), id.to_string().encode()),
        (field.into(), payload),
    ]))
}

fn error(id: &str, kind: ErrorKind, code: i64, current_rev: Option<u64>) -> Value {
    response(
        id,
        "error",
        RpcError {
            code,
            message: String::decode(&kind.encode()).unwrap(),
            data: ErrorData { kind, current_rev },
        }
        .encode(),
    )
}

#[test]
fn stale_revision_idempotency_and_exact_replay() {
    let scenario = Value::parse(SCENARIO).unwrap();
    let script = scenario.as_object().unwrap();
    let mut rev = u64::decode(&script["initial_rev"]).unwrap();
    let mut seq = u64::decode(&script["initial_seq"]).unwrap();
    let mut journal: Vec<Event> = Vec::new();
    let mut outcomes = BTreeMap::new();
    let Value::Array(steps) = &script["steps"] else {
        panic!("expected scenario steps");
    };

    for row in steps {
        let step = row.as_object().unwrap();
        let command = Command::decode(&step["command"]).unwrap();
        let params = &command.params;
        let reply = if let Some(cursor) = params.from_seq {
            let floor = step
                .get("retention_floor")
                .map_or(0, |floor| u64::decode(floor).unwrap());
            let replay: Vec<_> = journal
                .iter()
                .filter(|event| cursor >= floor && event.seq > cursor)
                .cloned()
                .collect();
            assert_eq!(replay.encode(), step["replayed"]);
            if cursor < floor {
                error(&command.id, ErrorKind::SnapshotRequired, -32002, None)
            } else {
                response(&command.id, "result", Object::new().encode())
            }
        } else {
            let key = (&params.project_id, &params.op_id);
            let key = (key.0.clone(), key.1.clone());
            let mut committed = Vec::new();
            let (field, payload) = outcomes.entry(key).or_insert_with(|| {
                if rev != params.expected_rev {
                    let error = error(&command.id, ErrorKind::StaleRevision, -32001, Some(rev));
                    return ("error", error.as_object().unwrap()["error"].clone());
                }
                rev += 1;
                seq += 1;
                let (kind, prev_hash) = match command.method.as_str() {
                    "run.start" => ("run.started", String::new()),
                    "run.stop" => ("run.stopped", format!("{:064x}", seq - 1)),
                    method => panic!("unexpected scenario method {method}"),
                };
                let event = Event {
                    seq,
                    project_id: params.project_id.clone(),
                    entity: "run-1".into(),
                    rev,
                    kind: kind.into(),
                    at: "2026-12-06T00:00:00Z".into(),
                    causation_op_id: params.op_id.clone(),
                    prev_hash,
                    payload: None,
                };
                journal.push(event.clone());
                committed.push(event);
                (
                    "result",
                    Object::from([("rev".into(), rev.encode())]).encode(),
                )
            });
            assert_eq!(committed.encode(), step["committed"]);
            response(&command.id, field, payload.clone())
        };
        assert_eq!(reply, step["response"]);
    }
}

#[test]
fn wire_integer_bounds() {
    let parse = |text| Value::parse(text).unwrap();
    assert_eq!(Revision::decode(&parse("1.00e2")).unwrap(), 100);
    assert_eq!(
        Revision::decode(&parse("9007199254740991")).unwrap(),
        9007199254740991
    );
    assert!(Revision::decode(&parse("9007199254740992")).is_err());
    assert!(Revision::decode(&parse("9007199254740991.1")).is_err());
    assert!(Revision::decode(&parse("-1")).is_err());
}
