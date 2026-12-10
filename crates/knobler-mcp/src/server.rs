//! Policy-gated KNOBLER MCP server.
//!
//! Supports the pinned MCP revisions:
//! - `2026-07-28`: stateless core (`server/discover` + per-request `_meta`)
//! - `2025-11-25`: stateful stdio (`initialize` + `notifications/initialized`)
//!
//! Every `tools/call` (including unknown tools) is checked against `knobler_policy`
//! and recorded in `knobler_store`'s hash-chained audit journal before any tool
//! handler runs.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, BufRead, Write},
};

use knobler_policy::{Boundary, Capability, PolicyDecision};
use knobler_proto::{Object, Value, Wire};
use knobler_store::{Change, EntityType, Store};
use knoblerd::{iso, read_line};

use crate::{
    policy::{PolicyGate, decision_labels, hebrew_denial_message},
    protocol::{
        COMPAT_PROTOCOL_VERSION, CallToolResult, DiscoverResult, ERR_INTERNAL,
        ERR_NOT_INITIALIZED, ERR_POLICY_DENIED, InitializeResult, PINNED_PROTOCOL_VERSION,
        PeerInfo, RpcError, RpcRequest, RpcResponse, SUPPORTED_PROTOCOL_VERSIONS, ToolAnnotations,
        ToolDefinition, extract_meta_tainted, extract_meta_version, is_supported_protocol_version,
        object_schema,
    },
};

/// Context passed to an authorized tool handler.
pub struct ToolContext<'a> {
    pub store: &'a mut Store,
    pub project: &'a str,
    pub now: u64,
}

pub type CapabilityResolver =
    Box<dyn Fn(&Object) -> Result<BTreeSet<Capability>, RpcError> + Send + Sync>;
pub type ToolHandler =
    Box<dyn Fn(&mut ToolContext<'_>, &Object) -> Result<CallToolResult, RpcError> + Send + Sync>;

/// A tool exposed by the KNOBLER MCP server.
pub struct RegisteredTool {
    pub definition: ToolDefinition,
    pub required_capabilities: CapabilityResolver,
    pub budget_cost: u64,
    pub handler: ToolHandler,
}

/// KNOBLER MCP server backed by `knobler-store` and gated by `knobler-policy`.
pub struct McpServer {
    store: Store,
    policy: PolicyGate,
    server_info: PeerInfo,
    tools: BTreeMap<String, RegisteredTool>,
    stateful_version: Option<String>,
    stateful_ready: bool,
}

impl McpServer {
    pub fn new(store: Store, policy: PolicyGate) -> Self {
        Self {
            store,
            policy,
            server_info: PeerInfo {
                name: "knobler-mcp".into(),
                version: env!("CARGO_PKG_VERSION").into(),
            },
            tools: BTreeMap::new(),
            stateful_version: None,
            stateful_ready: false,
        }
    }

    pub fn with_default_tools(store: Store, policy: PolicyGate) -> Self {
        let mut server = Self::new(store, policy);
        server.register_default_tools();
        server
    }

    pub fn register_tool(&mut self, tool: RegisteredTool) {
        self.tools.insert(tool.definition.name.clone(), tool);
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut Store {
        &mut self.store
    }

    pub fn policy(&self) -> &PolicyGate {
        &self.policy
    }

    pub fn policy_mut(&mut self) -> &mut PolicyGate {
        &mut self.policy
    }

    /// Registers KNOBLER's built-in store-backed and policy-demonstration tools.
    pub fn register_default_tools(&mut self) {
        self.register_tool(tool_audit_verify());
        self.register_tool(tool_project_state());
        self.register_tool(tool_journal_search());
        self.register_tool(tool_journal_tail());
        self.register_tool(tool_project_note());
        self.register_tool(tool_egress_dispatch());
    }

    /// Serves newline-delimited JSON-RPC 2.0 MCP frames until EOF.
    pub fn serve_io<R: BufRead, W: Write>(
        &mut self,
        reader: &mut R,
        writer: &mut W,
    ) -> io::Result<()> {
        let mut pending = Vec::new();
        while let Some(line) = read_line(reader, &mut pending)? {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(response) = self.handle_line(trimmed) {
                let mut encoded = response.encode().to_json();
                encoded.push('\n');
                writer.write_all(encoded.as_bytes())?;
                writer.flush()?;
            }
        }
        Ok(())
    }

    /// Parses and handles one JSON-RPC line. Returns `None` for notifications.
    pub fn handle_line(&mut self, line: &str) -> Option<RpcResponse> {
        match RpcRequest::parse_line(line) {
            Ok(request) => self.handle_request(request),
            Err(error) => Some(RpcResponse::err(None, error)),
        }
    }

    /// Dispatches one decoded MCP JSON-RPC request or notification.
    pub fn handle_request(&mut self, req: RpcRequest) -> Option<RpcResponse> {
        let is_notification = req.id.is_none();
        let response = match req.method.as_str() {
            "server/discover" => self.handle_discover(&req),
            "initialize" => self.handle_initialize(&req),
            "notifications/initialized" => {
                if self.stateful_version.is_some() {
                    self.stateful_ready = true;
                }
                return None;
            }
            "ping" => self.handle_ping(&req),
            "tools/list" => self.handle_tools_list(&req),
            "tools/call" => self.handle_tools_call(&req),
            other => Err(RpcError::method_not_found(other)),
        };

        if is_notification {
            return None;
        }
        let id = req.id?;
        match response {
            Ok(result) => Some(RpcResponse::ok(id, result)),
            Err(error) => Some(RpcResponse::err(Some(id), error)),
        }
    }

    fn handle_discover(&self, req: &RpcRequest) -> Result<Value, RpcError> {
        if let Some(requested) = extract_meta_version(&req.params)? {
            if !is_supported_protocol_version(&requested) {
                return Err(RpcError::unsupported_version(&requested));
            }
        }
        let result = DiscoverResult {
            supported_versions: SUPPORTED_PROTOCOL_VERSIONS
                .iter()
                .map(|v| (*v).into())
                .collect(),
            server_info: self.server_info.clone(),
            tools_list_changed: false,
            ttl_ms: 3_600_000,
            cache_scope: "private".into(),
        };
        Ok(result.encode())
    }

    fn handle_initialize(&mut self, req: &RpcRequest) -> Result<Value, RpcError> {
        let requested = req
            .params
            .get("protocolVersion")
            .ok_or_else(|| RpcError::invalid_params("missing protocolVersion"))
            .and_then(|v| {
                String::decode(v)
                    .map_err(|_| RpcError::invalid_params("protocolVersion must be a string"))
            })?;
        if !is_supported_protocol_version(&requested) {
            return Err(RpcError::unsupported_version(&requested));
        }
        let negotiated = if requested == PINNED_PROTOCOL_VERSION {
            PINNED_PROTOCOL_VERSION
        } else {
            COMPAT_PROTOCOL_VERSION
        };
        self.stateful_version = Some(negotiated.into());
        self.stateful_ready = false;
        let result = InitializeResult {
            protocol_version: negotiated.into(),
            server_info: self.server_info.clone(),
            tools_list_changed: false,
        };
        Ok(result.encode())
    }

    fn validate_request_version(&self, params: &Object) -> Result<&'static str, RpcError> {
        if let Some(version) = extract_meta_version(params)? {
            if version == PINNED_PROTOCOL_VERSION {
                return Ok(PINNED_PROTOCOL_VERSION);
            }
            if version == COMPAT_PROTOCOL_VERSION {
                return Ok(COMPAT_PROTOCOL_VERSION);
            }
            return Err(RpcError::unsupported_version(&version));
        }
        if let Some(stateful) = &self.stateful_version {
            if stateful == PINNED_PROTOCOL_VERSION {
                return Ok(PINNED_PROTOCOL_VERSION);
            }
            if stateful == COMPAT_PROTOCOL_VERSION {
                return Ok(COMPAT_PROTOCOL_VERSION);
            }
        }
        Err(RpcError {
            code: ERR_NOT_INITIALIZED,
            message: format!(
                "החיבור טרם אותחל ואין כותרת גרסת פרוטוקול בבקשה. דבר לא השתנה. בצעו {} ({}) או {} ({}).",
                iso("server/discover"),
                iso(PINNED_PROTOCOL_VERSION),
                iso("initialize"),
                iso(COMPAT_PROTOCOL_VERSION)
            ),
            data: None,
        })
    }

    fn handle_ping(&self, req: &RpcRequest) -> Result<Value, RpcError> {
        if let Some(version) = extract_meta_version(&req.params)? {
            if !is_supported_protocol_version(&version) {
                return Err(RpcError::unsupported_version(&version));
            }
        }
        Ok(Value::Object(Object::new()))
    }

    fn handle_tools_list(&self, req: &RpcRequest) -> Result<Value, RpcError> {
        let _version = self.validate_request_version(&req.params)?;
        let tools = self
            .tools
            .values()
            .map(|registered| registered.definition.encode())
            .collect();
        let mut obj = Object::new();
        obj.insert("tools".into(), Value::Array(tools));
        Ok(Value::Object(obj))
    }

    fn handle_tools_call(&mut self, req: &RpcRequest) -> Result<Value, RpcError> {
        let _version = self.validate_request_version(&req.params)?;
        let tainted = extract_meta_tainted(&req.params)?;
        let tool_name = req
            .params
            .get("name")
            .ok_or_else(|| RpcError::invalid_params("missing tool name"))
            .and_then(|v| {
                String::decode(v).map_err(|_| RpcError::invalid_params("tool name must be string"))
            })?;
        if tool_name.is_empty() {
            return Err(RpcError::invalid_params("tool name must not be empty"));
        }
        let arguments = match req.params.get("arguments") {
            None | Some(Value::Null) => Object::new(),
            Some(Value::Object(map)) => map.clone(),
            Some(_) => return Err(RpcError::invalid_params("arguments must be an object")),
        };
        let project_override = match arguments.get("project_id") {
            None => None,
            Some(v) => Some(
                String::decode(v)
                    .map_err(|_| RpcError::invalid_params("project_id must be a string"))?,
            ),
        };

        // Determine required capabilities and budget cost. Even for an unknown tool,
        // evaluate policy first so every denied invocation is logged to the audit chain.
        let (effects, cost, exists) = if let Some(registered) = self.tools.get(&tool_name) {
            let effects = (registered.required_capabilities)(&arguments)?;
            (effects, registered.budget_cost, true)
        } else {
            let mut effects = BTreeSet::new();
            effects.insert(Capability::Tool(tool_name.clone()));
            (effects, 1, false)
        };

        let outcome = self
            .policy
            .authorize_call(
                &mut self.store,
                project_override.as_deref(),
                Boundary::Dispatch,
                &effects,
                cost,
                tainted,
            )
            .map_err(|detail| RpcError {
                code: ERR_INTERNAL,
                message: format!(
                    "כשל פנימי בעת תיעוד החלטת מדיניות ({}). הפעולה לא בוצעה. בדקו את תקינות יומן הביקורת.",
                    iso(detail)
                ),
                data: None,
            })?;

        if outcome.decision != PolicyDecision::Allow {
            let (decision_tag, reason_tag) = decision_labels(outcome.decision);
            let mut data = Object::new();
            data.insert("decision".into(), Value::String(decision_tag.into()));
            data.insert("reason".into(), Value::String(reason_tag.into()));
            data.insert("tool".into(), Value::String(tool_name.clone()));
            data.insert("check_id".into(), Value::String(outcome.check_id));
            data.insert("audit_seq".into(), outcome.audit_seq.encode());
            data.insert("audit_kind".into(), Value::String(outcome.audit_kind));
            return Err(RpcError {
                code: ERR_POLICY_DENIED,
                message: hebrew_denial_message(&tool_name, outcome.decision),
                data: Some(Value::Object(data)),
            });
        }

        if !exists {
            return Err(RpcError::invalid_params(&format!(
                "unknown tool: {tool_name}"
            )));
        }

        let project = self.policy.plan().project.clone();
        let now = self.policy.current_time();
        let registered = self
            .tools
            .get(&tool_name)
            .ok_or_else(|| RpcError::invalid_params("tool missing"))?;
        let mut ctx = ToolContext {
            store: &mut self.store,
            project: &project,
            now,
        };
        let result = (registered.handler)(&mut ctx, &arguments)?;
        Ok(result.encode())
    }
}

fn tool_audit_verify() -> RegisteredTool {
    let name = "knobler.audit.verify";
    RegisteredTool {
        definition: ToolDefinition {
            name: name.into(),
            description: "Verify KNOBLER's hash-chained SQLite WAL audit journal and return head sequence."
                .into(),
            input_schema: object_schema(
                &[("project_id", "string", "Optional project identifier to assert scope.")],
                &[],
            ),
            annotations: Some(ToolAnnotations::read_only()),
        },
        required_capabilities: Box::new(|_| Ok(BTreeSet::from([Capability::Tool(name.into())]))),
        budget_cost: 1,
        handler: Box::new(|ctx, _| {
            let head_seq = ctx.store.audit_verify().map_err(|err| RpcError {
                code: ERR_INTERNAL,
                message: format!(
                    "אימות שרשרת יומן הביקורת נכשל ({}). דבר לא שונה. בדקו את קובץ היומן.",
                    iso(err)
                ),
                data: None,
            })?;
            let mut payload = Object::new();
            payload.insert("ok".into(), Value::Bool(true));
            payload.insert("head_seq".into(), head_seq.encode());
            payload.insert("project".into(), Value::String(ctx.project.into()));
            Ok(CallToolResult::ok_text(Value::Object(payload).to_json()))
        }),
    }
}

fn tool_project_state() -> RegisteredTool {
    let name = "knobler.project.state";
    RegisteredTool {
        definition: ToolDefinition {
            name: name.into(),
            description: "Read the latest committed state for a project entity from the KNOBLER journal."
                .into(),
            input_schema: object_schema(
                &[
                    ("entity_id", "string", "Entity ID within the project (defaults to project ID)."),
                    ("project_id", "string", "Optional project identifier to assert scope."),
                ],
                &[],
            ),
            annotations: Some(ToolAnnotations::read_only()),
        },
        required_capabilities: Box::new(|_| Ok(BTreeSet::from([Capability::Tool(name.into())]))),
        budget_cost: 1,
        handler: Box::new(|ctx, args| {
            let entity_id = match args.get("entity_id") {
                None => ctx.project.to_string(),
                Some(v) => String::decode(v)
                    .map_err(|_| RpcError::invalid_params("entity_id must be a string"))?,
            };
            let state = ctx
                .store
                .state(ctx.project, EntityType::Project, &entity_id)
                .map_err(|err| RpcError {
                    code: ERR_INTERNAL,
                    message: format!("שגיאה בקריאת מצב הפרויקט ({}). דבר לא השתנה.", iso(err)),
                    data: None,
                })?;
            let mut out = Object::new();
            out.insert("project".into(), Value::String(ctx.project.into()));
            out.insert("entity_id".into(), Value::String(entity_id));
            match state {
                None => {
                    out.insert("exists".into(), Value::Bool(false));
                }
                Some(event) => {
                    let bytes = ctx.store.read_payload(&event.payload).unwrap_or_default();
                    out.insert("exists".into(), Value::Bool(true));
                    out.insert("seq".into(), event.seq.encode());
                    out.insert("rev".into(), event.rev.encode());
                    out.insert("kind".into(), Value::String(event.kind));
                    out.insert("at".into(), Value::String(event.at));
                    out.insert(
                        "payload".into(),
                        Value::String(String::from_utf8_lossy(&bytes).into_owned()),
                    );
                }
            }
            Ok(CallToolResult::ok_text(Value::Object(out).to_json()))
        }),
    }
}

fn tool_journal_search() -> RegisteredTool {
    let name = "knobler.journal.search";
    RegisteredTool {
        definition: ToolDefinition {
            name: name.into(),
            description: "Search normalized text (including Hebrew niqqud and final-letter folding) in the project journal."
                .into(),
            input_schema: object_schema(
                &[
                    ("query", "string", "Literal phrase to search in the project journal."),
                    ("limit", "integer", "Maximum matches to return (1..=100, default 10)."),
                    ("project_id", "string", "Optional project identifier to assert scope."),
                ],
                &["query"],
            ),
            annotations: Some(ToolAnnotations::read_only()),
        },
        required_capabilities: Box::new(|_| Ok(BTreeSet::from([Capability::Tool(name.into())]))),
        budget_cost: 1,
        handler: Box::new(|ctx, args| {
            let query = args
                .get("query")
                .ok_or_else(|| RpcError::invalid_params("missing query"))
                .and_then(|v| {
                    String::decode(v).map_err(|_| RpcError::invalid_params("query must be string"))
                })?;
            let limit = match args.get("limit") {
                None => 10u32,
                Some(v) => {
                    let raw = u64::decode(v)
                        .map_err(|_| RpcError::invalid_params("limit must be a positive integer"))?;
                    raw.clamp(1, 100) as u32
                }
            };
            let matches = ctx
                .store
                .search(ctx.project, &query, limit)
                .map_err(|err| RpcError {
                    code: ERR_INTERNAL,
                    message: format!("שגיאה בחיפוש ביומן ({}). דבר לא השתנה.", iso(err)),
                    data: None,
                })?;
            let items: Vec<Value> = matches
                .into_iter()
                .map(|event| {
                    let mut item = Object::new();
                    item.insert("seq".into(), event.seq.encode());
                    item.insert("entity_type".into(), Value::String(event.entity_type));
                    item.insert("entity_id".into(), Value::String(event.entity_id));
                    item.insert("rev".into(), event.rev.encode());
                    item.insert("kind".into(), Value::String(event.kind));
                    if let Some(text) = event.search_text {
                        item.insert("text".into(), Value::String(text));
                    }
                    Value::Object(item)
                })
                .collect();
            let mut out = Object::new();
            out.insert("project".into(), Value::String(ctx.project.into()));
            out.insert("matches".into(), Value::Array(items));
            Ok(CallToolResult::ok_text(Value::Object(out).to_json()))
        }),
    }
}

fn tool_journal_tail() -> RegisteredTool {
    let name = "knobler.journal.tail";
    RegisteredTool {
        definition: ToolDefinition {
            name: name.into(),
            description: "Read recent journal events for the granted project after a sequence cursor."
                .into(),
            input_schema: object_schema(
                &[
                    ("from_seq", "integer", "Return events strictly after this sequence (default 0)."),
                    ("limit", "integer", "Maximum events to return (1..=100, default 20)."),
                    ("project_id", "string", "Optional project identifier to assert scope."),
                ],
                &[],
            ),
            annotations: Some(ToolAnnotations::read_only()),
        },
        required_capabilities: Box::new(|_| Ok(BTreeSet::from([Capability::Tool(name.into())]))),
        budget_cost: 1,
        handler: Box::new(|ctx, args| {
            let from_seq = match args.get("from_seq") {
                None => 0i64,
                Some(v) => i64::decode(v)
                    .map_err(|_| RpcError::invalid_params("from_seq must be an integer"))?,
            };
            let limit = match args.get("limit") {
                None => 20u32,
                Some(v) => {
                    let raw = u64::decode(v)
                        .map_err(|_| RpcError::invalid_params("limit must be a positive integer"))?;
                    raw.clamp(1, 100) as u32
                }
            };
            let events = ctx
                .store
                .events_after(from_seq, limit)
                .map_err(|err| RpcError {
                    code: ERR_INTERNAL,
                    message: format!("שגיאה בקריאת היומן ({}). דבר לא השתנה.", iso(err)),
                    data: None,
                })?;
            let filtered: Vec<Value> = events
                .into_iter()
                .filter(|event| event.project_id == ctx.project)
                .map(|event| {
                    let mut item = Object::new();
                    item.insert("seq".into(), event.seq.encode());
                    item.insert("entity_type".into(), Value::String(event.entity_type));
                    item.insert("entity_id".into(), Value::String(event.entity_id));
                    item.insert("rev".into(), event.rev.encode());
                    item.insert("kind".into(), Value::String(event.kind));
                    item.insert("at".into(), Value::String(event.at));
                    Value::Object(item)
                })
                .collect();
            let mut out = Object::new();
            out.insert("project".into(), Value::String(ctx.project.into()));
            out.insert("events".into(), Value::Array(filtered));
            Ok(CallToolResult::ok_text(Value::Object(out).to_json()))
        }),
    }
}

fn tool_project_note() -> RegisteredTool {
    let name = "knobler.project.note";
    RegisteredTool {
        definition: ToolDefinition {
            name: name.into(),
            description: "Append an audited project note event to the KNOBLER journal (requires write tool grant)."
                .into(),
            input_schema: object_schema(
                &[
                    ("entity_id", "string", "Entity ID for the note."),
                    ("text", "string", "Note content (UTF-8, preserved verbatim)."),
                    ("op_id", "string", "Idempotency operation ID."),
                    ("expected_rev", "integer", "Expected current revision (default 0)."),
                    ("project_id", "string", "Optional project identifier to assert scope."),
                ],
                &["entity_id", "text", "op_id"],
            ),
            annotations: Some(ToolAnnotations::write_local()),
        },
        required_capabilities: Box::new(|_| Ok(BTreeSet::from([Capability::Tool(name.into())]))),
        budget_cost: 1,
        handler: Box::new(|ctx, args| {
            let entity_id = args
                .get("entity_id")
                .ok_or_else(|| RpcError::invalid_params("missing entity_id"))
                .and_then(|v| {
                    String::decode(v)
                        .map_err(|_| RpcError::invalid_params("entity_id must be a string"))
                })?;
            let text = args
                .get("text")
                .ok_or_else(|| RpcError::invalid_params("missing text"))
                .and_then(|v| {
                    String::decode(v).map_err(|_| RpcError::invalid_params("text must be a string"))
                })?;
            let op_id = args
                .get("op_id")
                .ok_or_else(|| RpcError::invalid_params("missing op_id"))
                .and_then(|v| {
                    String::decode(v)
                        .map_err(|_| RpcError::invalid_params("op_id must be a string"))
                })?;
            let expected_rev = match args.get("expected_rev") {
                None => 0i64,
                Some(v) => i64::decode(v)
                    .map_err(|_| RpcError::invalid_params("expected_rev must be an integer"))?,
            };
            let at = ctx.now.to_string();
            let event = ctx
                .store
                .append(Change {
                    project_id: ctx.project,
                    entity_type: EntityType::Project,
                    entity_id: &entity_id,
                    expected_rev,
                    kind: "project.note",
                    at: &at,
                    causation_op_id: &op_id,
                    complete_step: false,
                    payload: text.as_bytes(),
                    search_text: Some(&text),
                })
                .map_err(|err| RpcError {
                    code: ERR_INTERNAL,
                    message: format!(
                        "כתיבת ההערה ליומן נכשלה ({}). דבר לא הושחת. בדקו את expected_rev ונסו שוב.",
                        iso(err)
                    ),
                    data: None,
                })?;
            let mut out = Object::new();
            out.insert("seq".into(), event.seq.encode());
            out.insert("rev".into(), event.rev.encode());
            out.insert("entity_id".into(), Value::String(event.entity_id));
            Ok(CallToolResult::ok_text(Value::Object(out).to_json()))
        }),
    }
}

fn tool_egress_dispatch() -> RegisteredTool {
    let name = "knobler.egress.dispatch";
    RegisteredTool {
        definition: ToolDefinition {
            name: name.into(),
            description: "Privileged network-sink tool requiring both tool and network capability grants; tainted inputs trigger Ask."
                .into(),
            input_schema: object_schema(
                &[
                    ("destination", "string", "Approved network destination identifier."),
                    ("payload", "string", "Payload to dispatch."),
                    ("project_id", "string", "Optional project identifier to assert scope."),
                ],
                &["destination", "payload"],
            ),
            annotations: Some(ToolAnnotations {
                read_only_hint: false,
                destructive_hint: false,
                idempotent_hint: false,
                open_world_hint: true,
            }),
        },
        required_capabilities: Box::new(|args| {
            let destination = args
                .get("destination")
                .ok_or_else(|| RpcError::invalid_params("missing destination"))
                .and_then(|v| {
                    String::decode(v)
                        .map_err(|_| RpcError::invalid_params("destination must be a string"))
                })?;
            Ok(BTreeSet::from([
                Capability::Tool(name.into()),
                Capability::Network(destination),
            ]))
        }),
        budget_cost: 1,
        handler: Box::new(|ctx, args| {
            let destination = args
                .get("destination")
                .ok_or_else(|| RpcError::invalid_params("missing destination"))
                .and_then(|v| {
                    String::decode(v)
                        .map_err(|_| RpcError::invalid_params("destination must be a string"))
                })?;
            let payload_str = args
                .get("payload")
                .ok_or_else(|| RpcError::invalid_params("missing payload"))
                .and_then(|v| {
                    String::decode(v)
                        .map_err(|_| RpcError::invalid_params("payload must be a string"))
                })?;
            let mut out = Object::new();
            out.insert("queued".into(), Value::Bool(true));
            out.insert("project".into(), Value::String(ctx.project.into()));
            out.insert("destination".into(), Value::String(destination));
            out.insert("bytes".into(), (payload_str.len() as u64).encode());
            Ok(CallToolResult::ok_text(Value::Object(out).to_json()))
        }),
    }
}
