//! Contract and end-to-end integration tests for `knobler-mcp` (T63 / AUT-04).

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use knobler_mcp::{
    COMPAT_PROTOCOL_VERSION, ClientError, ERR_INVALID_REQUEST, ERR_NOT_INITIALIZED,
    ERR_POLICY_DENIED, ERR_UNSUPPORTED_PROTOCOL_VERSION, META_KNOBLER_TAINTED,
    META_PROTOCOL_VERSION, McpClient, McpServer, PINNED_PROTOCOL_VERSION, PeerInfo, PolicyGate,
    ProtocolMode, RpcRequest, StdioTransport,
};
use knobler_policy::{Approval, Capability, Denial, PlanScope, PolicyDecision};
use knobler_proto::{Object, Value, Wire};
use knobler_store::{EntityType, Store};
use tempfile::TempDir;

fn make_gate(
    project: &str,
    capabilities: &[Capability],
    budget: u64,
    expires_at: u64,
    approved: bool,
    now: u64,
) -> PolicyGate {
    let plan = PlanScope {
        project: project.into(),
        digest: [0x5a; 32],
        capabilities: capabilities.iter().cloned().collect(),
        budget,
        expires_at,
    };
    let approval = approved.then(|| Approval::from_owner_approval(&plan));
    PolicyGate::new(plan, approval).with_fixed_now(now)
}

fn meta_2026(tainted: Option<bool>) -> Value {
    let mut meta = Object::new();
    meta.insert(
        META_PROTOCOL_VERSION.into(),
        Value::String(PINNED_PROTOCOL_VERSION.into()),
    );
    if let Some(flag) = tainted {
        meta.insert(META_KNOBLER_TAINTED.into(), Value::Bool(flag));
    }
    Value::Object(meta)
}

fn write_policy_file(dir: &Path, project: &str, capabilities: &[&str], budget: u64) -> PathBuf {
    let path = dir.join("policy.json");
    let caps = Value::Array(
        capabilities
            .iter()
            .map(|c| Value::String((*c).into()))
            .collect(),
    );
    let mut obj = Object::new();
    obj.insert("project".into(), Value::String(project.into()));
    obj.insert("plan_digest".into(), Value::String("ab".repeat(32)));
    obj.insert("approved".into(), Value::Bool(true));
    obj.insert("budget".into(), budget.encode());
    obj.insert("expires_at".into(), 2_000_000_000u64.encode());
    obj.insert("capabilities".into(), caps);
    fs::write(&path, Value::Object(obj).to_json()).unwrap();
    path
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn protocol_pinning_rejects_unpinned_revisions_batches_and_null_ids() {
    let tmp = TempDir::new().unwrap();
    let store = Store::open(&tmp.path().join("store")).unwrap();
    let gate = make_gate(
        "proj",
        &[Capability::Tool("knobler.audit.verify".into())],
        10,
        2_000_000_000,
        true,
        1_796_500_000,
    );
    let mut server = McpServer::with_default_tools(store, gate);

    // JSON-RPC batch arrays are forbidden in MCP 2025-06-18+.
    let batch_resp = server
        .handle_line(r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#)
        .unwrap();
    assert_eq!(batch_resp.error.unwrap().code, ERR_INVALID_REQUEST);

    // Explicit null id is forbidden.
    let null_id_resp = server
        .handle_line(r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#)
        .unwrap();
    assert_eq!(null_id_resp.error.unwrap().code, ERR_INVALID_REQUEST);

    // Uninitialized tools/list without _meta version fails with ERR_NOT_INITIALIZED.
    let uninit = server
        .handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
        .unwrap();
    assert_eq!(uninit.error.unwrap().code, ERR_NOT_INITIALIZED);

    // Unpinned protocol version in initialize is rejected with -32022.
    let bad_init = server
        .handle_line(
            r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"old","version":"0.1"}}}"#,
        )
        .unwrap();
    assert_eq!(
        bad_init.error.unwrap().code,
        ERR_UNSUPPORTED_PROTOCOL_VERSION
    );

    // Unpinned protocol version in _meta is rejected with -32022.
    let bad_meta = server
        .handle_line(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2025-03-26"}}}"#,
        )
        .unwrap();
    assert_eq!(
        bad_meta.error.unwrap().code,
        ERR_UNSUPPORTED_PROTOCOL_VERSION
    );

    // Stateless 2026-07-28 server/discover succeeds and advertises exact pinned versions.
    let discover = server
        .handle_line(
            r#"{"jsonrpc":"2.0","id":4,"method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}"#,
        )
        .unwrap();
    let result = discover.result.unwrap();
    let versions = result
        .as_object()
        .unwrap()
        .get("supportedVersions")
        .unwrap();
    assert_eq!(
        versions,
        &Value::Array(vec![
            Value::String(PINNED_PROTOCOL_VERSION.into()),
            Value::String(COMPAT_PROTOCOL_VERSION.into()),
        ])
    );
}

#[test]
fn server_enforces_policy_logs_denials_and_preserves_hebrew_bytes() {
    let tmp = TempDir::new().unwrap();
    let store = Store::open(&tmp.path().join("store")).unwrap();
    let gate = make_gate(
        "heb-proj",
        &[
            Capability::Tool("knobler.project.note".into()),
            Capability::Tool("knobler.journal.search".into()),
            Capability::Tool("knobler.egress.dispatch".into()),
            Capability::Network("https://allowed.invalid".into()),
        ],
        5,
        1_800_000_000,
        true,
        1_796_500_000,
    );
    let mut server = McpServer::with_default_tools(store, gate);

    // 1. Allowed write with Hebrew niqqud preserves exact bytes and is searchable without niqqud.
    let note_text = "שָׁלוֹם עוֹלָם — בדיקת MCP";
    let mut args = Object::new();
    args.insert("entity_id".into(), Value::String("note-1".into()));
    args.insert("text".into(), Value::String(note_text.into()));
    args.insert("op_id".into(), Value::String("op-note-1".into()));
    let mut params = Object::new();
    params.insert("name".into(), Value::String("knobler.project.note".into()));
    params.insert("arguments".into(), Value::Object(args));
    params.insert("_meta".into(), meta_2026(None));
    let write_resp = server
        .handle_request(RpcRequest {
            id: Some(knobler_mcp::RequestId::Number(1)),
            method: "tools/call".into(),
            params,
        })
        .unwrap();
    assert!(write_resp.error.is_none(), "{write_resp:?}");

    // Search without niqqud finds original verbatim UTF-8 string.
    let mut s_args = Object::new();
    s_args.insert("query".into(), Value::String("שלום עולם".into()));
    let mut s_params = Object::new();
    s_params.insert("name".into(), Value::String("knobler.journal.search".into()));
    s_params.insert("arguments".into(), Value::Object(s_args));
    s_params.insert("_meta".into(), meta_2026(None));
    let search_resp = server
        .handle_request(RpcRequest {
            id: Some(knobler_mcp::RequestId::Number(2)),
            method: "tools/call".into(),
            params: s_params,
        })
        .unwrap();
    let search_text = search_resp
        .result
        .unwrap()
        .as_object()
        .unwrap()
        .get("content")
        .unwrap()
        .to_json();
    assert!(search_text.contains(note_text), "search output: {search_text}");

    // 2. Denied call (ungranted tool `knobler.audit.verify`) returns -32000 and logs policy.deny.scope.
    let mut d_params = Object::new();
    d_params.insert("name".into(), Value::String("knobler.audit.verify".into()));
    d_params.insert("arguments".into(), Value::Object(Object::new()));
    d_params.insert("_meta".into(), meta_2026(None));
    let denied = server
        .handle_request(RpcRequest {
            id: Some(knobler_mcp::RequestId::Number(3)),
            method: "tools/call".into(),
            params: d_params,
        })
        .unwrap()
        .error
        .unwrap();
    assert_eq!(denied.code, ERR_POLICY_DENIED);
    let data = denied.data.unwrap();
    let data_obj = data.as_object().unwrap();
    assert_eq!(
        data_obj.get("audit_kind"),
        Some(&Value::String("policy.deny.scope".into()))
    );
    let denied_check_id = String::decode(data_obj.get("check_id").unwrap()).unwrap();
    let logged = server
        .store()
        .state("heb-proj", EntityType::PolicyDecision, &denied_check_id)
        .unwrap()
        .unwrap();
    assert_eq!(logged.kind, "policy.deny.scope");

    // 3. Unknown tool name is ALSO logged as policy.deny.scope.
    let mut u_params = Object::new();
    u_params.insert("name".into(), Value::String("evil.rm_rf".into()));
    u_params.insert("arguments".into(), Value::Object(Object::new()));
    u_params.insert("_meta".into(), meta_2026(None));
    let unknown_denied = server
        .handle_request(RpcRequest {
            id: Some(knobler_mcp::RequestId::Number(4)),
            method: "tools/call".into(),
            params: u_params,
        })
        .unwrap()
        .error
        .unwrap();
    assert_eq!(unknown_denied.code, ERR_POLICY_DENIED);
    assert_eq!(
        unknown_denied
            .data
            .unwrap()
            .as_object()
            .unwrap()
            .get("audit_kind"),
        Some(&Value::String("policy.deny.scope".into()))
    );

    // 4. Tainted input reaching privileged network sink yields Ask and logs policy.ask.tainted_sink.
    let mut e_args = Object::new();
    e_args.insert(
        "destination".into(),
        Value::String("https://allowed.invalid".into()),
    );
    e_args.insert("payload".into(), Value::String("from-web".into()));
    let mut e_params = Object::new();
    e_params.insert(
        "name".into(),
        Value::String("knobler.egress.dispatch".into()),
    );
    e_params.insert("arguments".into(), Value::Object(e_args.clone()));
    e_params.insert("_meta".into(), meta_2026(Some(true)));
    let asked = server
        .handle_request(RpcRequest {
            id: Some(knobler_mcp::RequestId::Number(5)),
            method: "tools/call".into(),
            params: e_params,
        })
        .unwrap()
        .error
        .unwrap();
    assert_eq!(asked.code, ERR_POLICY_DENIED);
    assert_eq!(
        asked.data.unwrap().as_object().unwrap().get("audit_kind"),
        Some(&Value::String("policy.ask.tainted_sink".into()))
    );

    // 5. Untainted call to the same granted destination succeeds.
    let mut ok_e_params = Object::new();
    ok_e_params.insert(
        "name".into(),
        Value::String("knobler.egress.dispatch".into()),
    );
    ok_e_params.insert("arguments".into(), Value::Object(e_args));
    ok_e_params.insert("_meta".into(), meta_2026(Some(false)));
    let ok_e = server
        .handle_request(RpcRequest {
            id: Some(knobler_mcp::RequestId::Number(6)),
            method: "tools/call".into(),
            params: ok_e_params,
        })
        .unwrap();
    assert!(ok_e.error.is_none(), "{ok_e:?}");

    // 6. Expiry denial is logged.
    server.policy_mut().set_now(Some(1_800_000_000));
    let mut exp_params = Object::new();
    exp_params.insert("name".into(), Value::String("knobler.journal.search".into()));
    let mut exp_args = Object::new();
    exp_args.insert("query".into(), Value::String("שלום".into()));
    exp_params.insert("arguments".into(), Value::Object(exp_args));
    exp_params.insert("_meta".into(), meta_2026(None));
    let expired = server
        .handle_request(RpcRequest {
            id: Some(knobler_mcp::RequestId::Number(7)),
            method: "tools/call".into(),
            params: exp_params,
        })
        .unwrap()
        .error
        .unwrap();
    assert_eq!(
        expired.data.unwrap().as_object().unwrap().get("audit_kind"),
        Some(&Value::String("policy.deny.expired".into()))
    );

    // 7. Revoking approval logs policy.deny.approval_required.
    server.policy_mut().set_now(Some(1_796_500_000));
    server.policy_mut().revoke_approval();
    let mut rev_params = Object::new();
    rev_params.insert("name".into(), Value::String("knobler.journal.search".into()));
    let mut rev_args = Object::new();
    rev_args.insert("query".into(), Value::String("שלום".into()));
    rev_params.insert("arguments".into(), Value::Object(rev_args));
    rev_params.insert("_meta".into(), meta_2026(None));
    let revoked = server
        .handle_request(RpcRequest {
            id: Some(knobler_mcp::RequestId::Number(8)),
            method: "tools/call".into(),
            params: rev_params,
        })
        .unwrap()
        .error
        .unwrap();
    assert_eq!(
        revoked.data.unwrap().as_object().unwrap().get("audit_kind"),
        Some(&Value::String("policy.deny.approval_required".into()))
    );

    // Hash chain integrity passes across all recorded events.
    assert!(server.store().audit_verify().unwrap() >= 8);
}

#[test]
fn stdio_client_talks_to_knobler_mcp_server_binary_under_policy() {
    let tmp = TempDir::new().unwrap();
    let store_dir = tmp.path().join("server-store");
    let policy_path = write_policy_file(
        tmp.path(),
        "stdio-proj",
        &["tool:knobler.audit.verify", "tool:knobler.journal.tail"],
        4,
    );
    let server_bin = env!("CARGO_BIN_EXE_knobler-mcp-server");
    let store_str = store_dir.to_str().unwrap();
    let policy_str = policy_path.to_str().unwrap();

    // Test 2026-07-28 stateless mode
    let transport = StdioTransport::spawn(
        server_bin,
        &[
            "--store",
            store_str,
            "--policy",
            policy_str,
            "--now",
            "1796500000",
        ],
    )
    .unwrap();
    let mut client = McpClient::new(
        transport,
        "knobler-local",
        PeerInfo {
            name: "test-client".into(),
            version: "1.0.0".into(),
        },
    );
    let mode = client.connect_auto().unwrap();
    assert_eq!(mode, ProtocolMode::Stateless2026);
    let status = client.probe(1_796_500_000);
    assert!(status.configured);
    assert!(status.authenticated);
    assert_eq!(status.protocol_version.as_deref(), Some(PINNED_PROTOCOL_VERSION));
    assert_eq!(status.tested_ops, vec!["ping", "tools/list"]);
    assert!(status.current_failure.is_none());

    let tools = client.list_tools().unwrap();
    assert!(tools.iter().any(|t| t.name == "knobler.audit.verify"));

    let out = client.call_tool("knobler.audit.verify", Object::new()).unwrap();
    assert!(out.tainted, "external MCP output must always be tainted");
    assert_eq!(out.provenance, "mcp://knobler-local/knobler.audit.verify");
    assert!(!out.result.is_error);

    // Calling ungranted tool fails with -32000 policy denial
    let mut note_args = Object::new();
    note_args.insert("entity_id".into(), Value::String("n1".into()));
    note_args.insert("text".into(), Value::String("denied".into()));
    note_args.insert("op_id".into(), Value::String("op-1".into()));
    let denied = client.call_tool("knobler.project.note", note_args).unwrap_err();
    match denied {
        ClientError::Rpc(err) => {
            assert_eq!(err.code, ERR_POLICY_DENIED);
            assert_eq!(
                err.data.unwrap().as_object().unwrap().get("audit_kind"),
                Some(&Value::String("policy.deny.scope".into()))
            );
        }
        other => panic!("expected Rpc policy denial, got {other:?}"),
    }
    client.shutdown().unwrap();

    // Verify server journal durably recorded both allow and deny with intact hash chain
    let reopened = Store::open(&store_dir).unwrap();
    let events = reopened.events_after(0, 50).unwrap();
    assert!(events.iter().any(|e| e.kind == "policy.allow"));
    assert!(events.iter().any(|e| e.kind == "policy.deny.scope"));
    assert!(reopened.audit_verify().unwrap() >= 2);
}

#[test]
fn client_connects_to_external_python_peer_and_rejects_unpinned_revisions() {
    let script = repo_root().join("integrations/mcp/fixture_peer_server.py");
    let script_str = script.to_str().unwrap();

    // 1. External Python peer in 2026-07-28 mode + client-side policy gating
    let tmp = TempDir::new().unwrap();
    let mut client_store = Store::open(&tmp.path().join("client-store")).unwrap();
    let mut client_gate = make_gate(
        "client-proj",
        &[Capability::Tool("mcp.client.py-peer.fixture.echo".into())],
        5,
        2_000_000_000,
        true,
        1_796_500_000,
    );

    let transport = StdioTransport::spawn("python3", &[script_str, "--mode", "2026-07-28"]).unwrap();
    let mut client = McpClient::new(
        transport,
        "py-peer",
        PeerInfo {
            name: "knobler-test".into(),
            version: "0.0.0".into(),
        },
    );
    assert_eq!(client.connect_auto().unwrap(), ProtocolMode::Stateless2026);
    let tools = client.list_tools().unwrap();
    assert!(tools.iter().any(|t| t.name == "fixture.echo"));

    let mut echo_args = Object::new();
    echo_args.insert("message".into(), Value::String("שלום מהשרת החיצוני".into()));
    let echoed = client
        .call_tool_under_policy(
            &mut client_store,
            &mut client_gate,
            "fixture.echo",
            echo_args,
            &BTreeSet::new(),
            1,
            false,
        )
        .unwrap();
    assert!(echoed.tainted);
    assert_eq!(echoed.provenance, "mcp://py-peer/fixture.echo");
    assert_eq!(echoed.result.content[0].text, "שלום מהשרת החיצוני");

    // Ungranted external tool `fixture.add` is blocked by client-side policy and logged in client_store!
    let mut add_args = Object::new();
    add_args.insert("a".into(), 2i64.encode());
    add_args.insert("b".into(), 3i64.encode());
    let blocked = client
        .call_tool_under_policy(
            &mut client_store,
            &mut client_gate,
            "fixture.add",
            add_args,
            &BTreeSet::new(),
            1,
            false,
        )
        .unwrap_err();
    match blocked {
        ClientError::PolicyDenied {
            decision,
            audit_seq,
            ..
        } => {
            assert_eq!(decision, PolicyDecision::Deny(Denial::Scope));
            assert!(audit_seq > 0);
        }
        other => panic!("expected PolicyDenied, got {other:?}"),
    }
    client.shutdown().unwrap();

    // 2. External Python peer in 2025-11-25 mode (connect_auto falls back strictly to pinned 2025-11-25)
    let t2025 = StdioTransport::spawn("python3", &[script_str, "--mode", "2025-11-25"]).unwrap();
    let mut c2025 = McpClient::new(
        t2025,
        "py-peer-2025",
        PeerInfo {
            name: "knobler-test".into(),
            version: "0.0.0".into(),
        },
    );
    assert_eq!(c2025.connect_auto().unwrap(), ProtocolMode::Stateful2025);
    let mut add_args2 = Object::new();
    add_args2.insert("a".into(), 19i64.encode());
    add_args2.insert("b".into(), 23i64.encode());
    let sum = c2025.call_tool("fixture.add", add_args2).unwrap();
    assert_eq!(sum.result.content[0].text, "42");
    assert!(sum.tainted);
    c2025.shutdown().unwrap();

    // 3. Rogue unpinned peer (`2024-11-05`) is rejected by McpClient and surfaces failure in ConnectorStatus.
    let trogue = StdioTransport::spawn("python3", &[script_str, "--mode", "unpinned"]).unwrap();
    let mut crogue = McpClient::new(
        trogue,
        "py-peer-rogue",
        PeerInfo {
            name: "knobler-test".into(),
            version: "0.0.0".into(),
        },
    );
    let status = crogue.probe(1_796_500_000);
    assert!(status.configured);
    assert!(!status.authenticated);
    assert!(status.protocol_version.is_none());
    assert!(
        status
            .current_failure
            .as_deref()
            .is_some_and(|msg| msg.contains("2024-11-05")),
        "unexpected status: {status:?}"
    );
    crogue.shutdown().unwrap();
}

#[test]
fn budget_exhaustion_cross_project_denial_and_tail_isolation() {
    let tmp = TempDir::new().unwrap();
    let mut store = Store::open(&tmp.path().join("store")).unwrap();
    // Seed an event in a different project to confirm journal.tail never leaks it.
    store
        .append(knobler_store::Change {
            project_id: "other-secret-proj",
            entity_type: EntityType::Project,
            entity_id: "secret-1",
            expected_rev: 0,
            kind: "project.note",
            at: "1796500000",
            causation_op_id: "op-other-1",
            complete_step: false,
            payload: b"secret-from-other-project",
            search_text: None,
        })
        .unwrap();
    store
        .append(knobler_store::Change {
            project_id: "proj-a",
            entity_type: EntityType::Project,
            entity_id: "proj-a",
            expected_rev: 0,
            kind: "project.created",
            at: "1796500000",
            causation_op_id: "op-proj-a-1",
            complete_step: false,
            payload: b"hello-proj-a",
            search_text: None,
        })
        .unwrap();

    let gate = make_gate(
        "proj-a",
        &[
            Capability::Tool("knobler.journal.tail".into()),
            Capability::Tool("knobler.project.state".into()),
        ],
        2, // Only 2 units of budget
        2_000_000_000,
        true,
        1_796_500_000,
    );
    let mut server = McpServer::with_default_tools(store, gate);

    // 1. Cross-project override is denied with approval_mismatch and logged.
    let mut cross_args = Object::new();
    cross_args.insert("project_id".into(), Value::String("other-secret-proj".into()));
    let mut cross_params = Object::new();
    cross_params.insert("name".into(), Value::String("knobler.journal.tail".into()));
    cross_params.insert("arguments".into(), Value::Object(cross_args));
    cross_params.insert("_meta".into(), meta_2026(None));
    let cross_err = server
        .handle_request(RpcRequest {
            id: Some(knobler_mcp::RequestId::Number(1)),
            method: "tools/call".into(),
            params: cross_params,
        })
        .unwrap()
        .error
        .unwrap();
    assert_eq!(cross_err.code, ERR_POLICY_DENIED);
    assert_eq!(
        cross_err
            .data
            .unwrap()
            .as_object()
            .unwrap()
            .get("audit_kind"),
        Some(&Value::String("policy.deny.approval_mismatch".into()))
    );

    // 2. journal.tail (budget 1/2) returns only proj-a events, never other-secret-proj.
    let mut tail_params = Object::new();
    tail_params.insert("name".into(), Value::String("knobler.journal.tail".into()));
    tail_params.insert("arguments".into(), Value::Object(Object::new()));
    tail_params.insert("_meta".into(), meta_2026(None));
    let tail_resp = server
        .handle_request(RpcRequest {
            id: Some(knobler_mcp::RequestId::Number(2)),
            method: "tools/call".into(),
            params: tail_params,
        })
        .unwrap();
    let tail_json = tail_resp.result.unwrap().to_json();
    assert!(tail_json.contains("proj-a"));
    assert!(!tail_json.contains("other-secret-proj"));
    assert!(!tail_json.contains("secret-1"));

    // 3. project.state (budget 2/2) reads proj-a state.
    let mut st_params = Object::new();
    st_params.insert("name".into(), Value::String("knobler.project.state".into()));
    st_params.insert("arguments".into(), Value::Object(Object::new()));
    st_params.insert("_meta".into(), meta_2026(None));
    let st_resp = server
        .handle_request(RpcRequest {
            id: Some(knobler_mcp::RequestId::Number(3)),
            method: "tools/call".into(),
            params: st_params,
        })
        .unwrap();
    let st_json = st_resp.result.unwrap().to_json();
    assert!(st_json.contains("hello-proj-a"));

    // 4. Third call exceeds budget (2/2 used) -> policy.deny.budget logged!
    let mut bud_params = Object::new();
    bud_params.insert("name".into(), Value::String("knobler.project.state".into()));
    bud_params.insert("arguments".into(), Value::Object(Object::new()));
    bud_params.insert("_meta".into(), meta_2026(None));
    let bud_err = server
        .handle_request(RpcRequest {
            id: Some(knobler_mcp::RequestId::Number(4)),
            method: "tools/call".into(),
            params: bud_params,
        })
        .unwrap()
        .error
        .unwrap();
    assert_eq!(bud_err.code, ERR_POLICY_DENIED);
    assert_eq!(
        bud_err.data.unwrap().as_object().unwrap().get("audit_kind"),
        Some(&Value::String("policy.deny.budget".into()))
    );
    assert!(server.store().audit_verify().unwrap() >= 6);
}

