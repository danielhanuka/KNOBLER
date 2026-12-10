//! Pinned Model Context Protocol (MCP) wire types, framing and version rules.
//!
//! Verified against the official MCP specification on 2026-12-06:
//! - Primary revision: `2026-07-28` (stateless core with `server/discover`,
//!   per-request `_meta["io.modelcontextprotocol/protocolVersion"]`, and
//!   `-32022` `UnsupportedProtocolVersionError`).
//! - Compatibility revision: `2025-11-25` (stateful `initialize` and
//!   `notifications/initialized` handshake for existing stdio MCP clients).
//!
//! Unpinned protocol revisions and JSON-RPC batch arrays are rejected.

use std::fmt;

use knobler_proto::{Object, Value, Wire};
use knoblerd::iso;

/// Latest MCP specification revision verified on 2026-12-06.
pub const PINNED_PROTOCOL_VERSION: &str = "2026-07-28";

/// Previous stable MCP specification revision supported for stateful stdio peers.
pub const COMPAT_PROTOCOL_VERSION: &str = "2025-11-25";

/// Exact set of protocol revisions accepted by the KNOBLER MCP server and client.
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] =
    &[PINNED_PROTOCOL_VERSION, COMPAT_PROTOCOL_VERSION];

/// Reserved `_meta` keys defined by MCP `2026-07-28`.
pub const META_PROTOCOL_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
pub const META_CLIENT_INFO: &str = "io.modelcontextprotocol/clientInfo";
pub const META_CLIENT_CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
pub const META_SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";
pub const META_KNOBLER_TAINTED: &str = "io.knobler/tainted";

/// Standard JSON-RPC 2.0 and MCP error codes.
pub const ERR_PARSE: i64 = -32700;
pub const ERR_INVALID_REQUEST: i64 = -32600;
pub const ERR_METHOD_NOT_FOUND: i64 = -32601;
pub const ERR_INVALID_PARAMS: i64 = -32602;
pub const ERR_INTERNAL: i64 = -32603;
pub const ERR_POLICY_DENIED: i64 = -32000;
pub const ERR_NOT_INITIALIZED: i64 = -32002;
pub const ERR_NOT_AUTHORIZED: i64 = -32003;
pub const ERR_UNSUPPORTED_PROTOCOL_VERSION: i64 = -32022;

/// Protocol mode negotiated or configured for an MCP client.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtocolMode {
    /// MCP `2026-07-28` stateless core (`server/discover` + per-request `_meta`).
    Stateless2026,
    /// MCP `2025-11-25` stateful stdio (`initialize` + `notifications/initialized`).
    Stateful2025,
}

impl ProtocolMode {
    pub fn version(self) -> &'static str {
        match self {
            Self::Stateless2026 => PINNED_PROTOCOL_VERSION,
            Self::Stateful2025 => COMPAT_PROTOCOL_VERSION,
        }
    }

    pub fn from_version(version: &str) -> Option<Self> {
        match version {
            PINNED_PROTOCOL_VERSION => Some(Self::Stateless2026),
            COMPAT_PROTOCOL_VERSION => Some(Self::Stateful2025),
            _ => None,
        }
    }
}

pub fn is_supported_protocol_version(version: &str) -> bool {
    SUPPORTED_PROTOCOL_VERSIONS.contains(&version)
}

/// JSON-RPC 2.0 request identifier (string or safe integer).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RequestId {
    String(String),
    Number(i64),
}

impl RequestId {
    pub fn decode(value: &Value) -> Result<Self, String> {
        match value {
            Value::String(s) => Ok(Self::String(s.clone())),
            Value::Number(_) => i64::decode(value).map(Self::Number),
            _ => Err("request id must be a string or integer".into()),
        }
    }

    pub fn encode(&self) -> Value {
        match self {
            Self::String(s) => Value::String(s.clone()),
            Self::Number(n) => n.encode(),
        }
    }
}

/// Decoded JSON-RPC 2.0 request or notification.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RpcRequest {
    pub id: Option<RequestId>,
    pub method: String,
    pub params: Object,
}

impl RpcRequest {
    pub fn parse_line(line: &str) -> Result<Self, RpcError> {
        let value = Value::parse(line).map_err(|detail| RpcError {
            code: ERR_PARSE,
            message: format!(
                "לא ניתן לפענח בקשת {} ({}). דבר לא השתנה. שלחו JSON תקין בשורה אחת.",
                iso("JSON-RPC"),
                iso(detail)
            ),
            data: None,
        })?;
        // MCP 2025-06-18+ removed JSON-RPC batch arrays.
        if matches!(value, Value::Array(_)) {
            return Err(RpcError {
                code: ERR_INVALID_REQUEST,
                message: format!(
                    "בקשות אצווה (batch) אינן נתמכות בגרסאות {} המוצמדות. דבר לא השתנה. שלחו בקשה אחת בכל שורה.",
                    iso("MCP")
                ),
                data: None,
            });
        }
        let object = value.as_object().map_err(|_| RpcError {
            code: ERR_INVALID_REQUEST,
            message: "בקשת MCP חייבת להיות אובייקט JSON. דבר לא השתנה. בדקו את מבנה ההודעה."
                .into(),
            data: None,
        })?;
        let jsonrpc = object
            .get("jsonrpc")
            .and_then(|v| String::decode(v).ok())
            .unwrap_or_default();
        if jsonrpc != "2.0" {
            return Err(RpcError {
                code: ERR_INVALID_REQUEST,
                message: format!(
                    "נדרשת גרסת {}. דבר לא השתנה. הוסיפו שדה jsonrpc תקין.",
                    iso("jsonrpc: 2.0")
                ),
                data: None,
            });
        }
        let id = match object.get("id") {
            None => None,
            Some(Value::Null) => {
                return Err(RpcError {
                    code: ERR_INVALID_REQUEST,
                    message: "מזהה הבקשה (id) אינו יכול להיות null. דבר לא השתנה. השתמשו במחרוזת או במספר שלם."
                        .into(),
                    data: None,
                });
            }
            Some(raw_id) => Some(RequestId::decode(raw_id).map_err(|_| RpcError {
                code: ERR_INVALID_REQUEST,
                message: "מזהה הבקשה (id) אינו תקין. דבר לא השתנה. השתמשו במחרוזת או במספר שלם."
                    .into(),
                data: None,
            })?),
        };
        let method = object
            .get("method")
            .and_then(|v| String::decode(v).ok())
            .filter(|m| !m.is_empty())
            .ok_or_else(|| RpcError {
                code: ERR_INVALID_REQUEST,
                message: "חסר שם פעולה (method) בבקשה. דבר לא השתנה. ציינו method תקין.".into(),
                data: None,
            })?;
        let params = match object.get("params") {
            None | Some(Value::Null) => Object::new(),
            Some(Value::Object(map)) => map.clone(),
            Some(_) => {
                return Err(RpcError {
                    code: ERR_INVALID_PARAMS,
                    message: "השדה params חייב להיות אובייקט JSON. דבר לא השתנה. תקנו את הפרמטרים."
                        .into(),
                    data: None,
                });
            }
        };
        Ok(Self { id, method, params })
    }

    pub fn encode(&self) -> Value {
        let mut obj = Object::new();
        obj.insert("jsonrpc".into(), Value::String("2.0".into()));
        if let Some(id) = &self.id {
            obj.insert("id".into(), id.encode());
        }
        obj.insert("method".into(), Value::String(self.method.clone()));
        if !self.params.is_empty() {
            obj.insert("params".into(), Value::Object(self.params.clone()));
        }
        Value::Object(obj)
    }
}

/// JSON-RPC 2.0 error payload.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl RpcError {
    pub fn unsupported_version(requested: &str) -> Self {
        let mut data = Object::new();
        data.insert(
            "supported".into(),
            Value::Array(
                SUPPORTED_PROTOCOL_VERSIONS
                    .iter()
                    .map(|v| Value::String((*v).into()))
                    .collect(),
            ),
        );
        data.insert("requested".into(), Value::String(requested.into()));
        Self {
            code: ERR_UNSUPPORTED_PROTOCOL_VERSION,
            message: format!(
                "גרסת הפרוטוקול {} אינה נתמכת. דבר לא השתנה. השתמשו באחת הגרסאות המוצמדות: {} או {}.",
                iso(requested),
                iso(PINNED_PROTOCOL_VERSION),
                iso(COMPAT_PROTOCOL_VERSION)
            ),
            data: Some(Value::Object(data)),
        }
    }

    pub fn method_not_found(method: &str) -> Self {
        Self {
            code: ERR_METHOD_NOT_FOUND,
            message: format!(
                "הפעולה {} אינה קיימת בשרת MCP. דבר לא השתנה. בדקו את רשימת היכולות.",
                iso(method)
            ),
            data: None,
        }
    }

    pub fn invalid_params(detail: &str) -> Self {
        Self {
            code: ERR_INVALID_PARAMS,
            message: format!(
                "פרמטרים לא תקינים ({}). דבר לא השתנה. בדקו את סכימת הכלי.",
                iso(detail)
            ),
            data: None,
        }
    }

    pub fn encode(&self) -> Value {
        let mut obj = Object::new();
        obj.insert("code".into(), self.code.encode());
        obj.insert("message".into(), Value::String(self.message.clone()));
        if let Some(data) = &self.data {
            obj.insert("data".into(), data.clone());
        }
        Value::Object(obj)
    }

    pub fn decode(value: &Value) -> Result<Self, String> {
        let obj = value.as_object()?;
        let code = obj
            .get("code")
            .ok_or_else(|| "missing error code".to_string())
            .and_then(i64::decode)?;
        let message = obj
            .get("message")
            .ok_or_else(|| "missing error message".to_string())
            .and_then(String::decode)?;
        let data = obj.get("data").cloned();
        Ok(Self {
            code,
            message,
            data,
        })
    }
}

impl fmt::Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "JSON-RPC error {}: {}", self.code, self.message)
    }
}

impl std::error::Error for RpcError {}

/// JSON-RPC 2.0 response envelope.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RpcResponse {
    pub id: Option<RequestId>,
    pub result: Option<Value>,
    pub error: Option<RpcError>,
}

impl RpcResponse {
    pub fn ok(id: RequestId, result: Value) -> Self {
        Self {
            id: Some(id),
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: Option<RequestId>, error: RpcError) -> Self {
        Self {
            id,
            result: None,
            error: Some(error),
        }
    }

    pub fn encode(&self) -> Value {
        let mut obj = Object::new();
        obj.insert("jsonrpc".into(), Value::String("2.0".into()));
        obj.insert(
            "id".into(),
            self.id.as_ref().map_or(Value::Null, RequestId::encode),
        );
        if let Some(result) = &self.result {
            obj.insert("result".into(), result.clone());
        } else if let Some(error) = &self.error {
            obj.insert("error".into(), error.encode());
        }
        Value::Object(obj)
    }

    pub fn decode(value: &Value) -> Result<Self, String> {
        let obj = value.as_object()?;
        let jsonrpc = obj
            .get("jsonrpc")
            .and_then(|v| String::decode(v).ok())
            .unwrap_or_default();
        if jsonrpc != "2.0" {
            return Err("expected jsonrpc 2.0 response".into());
        }
        let id = match obj.get("id") {
            None | Some(Value::Null) => None,
            Some(raw) => Some(RequestId::decode(raw)?),
        };
        let result = obj.get("result").cloned();
        let error = obj.get("error").map(RpcError::decode).transpose()?;
        if result.is_none() && error.is_none() {
            return Err("response must contain result or error".into());
        }
        Ok(Self { id, result, error })
    }
}

/// Server or client implementation metadata.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PeerInfo {
    pub name: String,
    pub version: String,
}

impl PeerInfo {
    pub fn encode(&self) -> Value {
        let mut obj = Object::new();
        obj.insert("name".into(), Value::String(self.name.clone()));
        obj.insert("version".into(), Value::String(self.version.clone()));
        Value::Object(obj)
    }

    pub fn decode(value: &Value) -> Result<Self, String> {
        let obj = value.as_object()?;
        let name = obj
            .get("name")
            .ok_or_else(|| "missing peer name".to_string())
            .and_then(String::decode)?;
        let version = obj
            .get("version")
            .ok_or_else(|| "missing peer version".to_string())
            .and_then(String::decode)?;
        Ok(Self { name, version })
    }
}

/// Optional MCP tool behavior annotations.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToolAnnotations {
    pub read_only_hint: bool,
    pub destructive_hint: bool,
    pub idempotent_hint: bool,
    pub open_world_hint: bool,
}

impl ToolAnnotations {
    pub fn read_only() -> Self {
        Self {
            read_only_hint: true,
            destructive_hint: false,
            idempotent_hint: true,
            open_world_hint: false,
        }
    }

    pub fn write_local() -> Self {
        Self {
            read_only_hint: false,
            destructive_hint: false,
            idempotent_hint: false,
            open_world_hint: false,
        }
    }

    pub fn encode(&self) -> Value {
        let mut obj = Object::new();
        obj.insert("readOnlyHint".into(), Value::Bool(self.read_only_hint));
        obj.insert("destructiveHint".into(), Value::Bool(self.destructive_hint));
        obj.insert("idempotentHint".into(), Value::Bool(self.idempotent_hint));
        obj.insert("openWorldHint".into(), Value::Bool(self.open_world_hint));
        Value::Object(obj)
    }

    pub fn decode(value: &Value) -> Result<Self, String> {
        let obj = value.as_object()?;
        Ok(Self {
            read_only_hint: obj
                .get("readOnlyHint")
                .map(bool::decode)
                .transpose()?
                .unwrap_or(false),
            destructive_hint: obj
                .get("destructiveHint")
                .map(bool::decode)
                .transpose()?
                .unwrap_or(true),
            idempotent_hint: obj
                .get("idempotentHint")
                .map(bool::decode)
                .transpose()?
                .unwrap_or(false),
            open_world_hint: obj
                .get("openWorldHint")
                .map(bool::decode)
                .transpose()?
                .unwrap_or(true),
        })
    }
}

/// MCP tool definition returned by `tools/list`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: Object,
    pub annotations: Option<ToolAnnotations>,
}

impl ToolDefinition {
    pub fn encode(&self) -> Value {
        let mut obj = Object::new();
        obj.insert("name".into(), Value::String(self.name.clone()));
        obj.insert("description".into(), Value::String(self.description.clone()));
        obj.insert(
            "inputSchema".into(),
            Value::Object(self.input_schema.clone()),
        );
        if let Some(annotations) = &self.annotations {
            obj.insert("annotations".into(), annotations.encode());
        }
        Value::Object(obj)
    }

    pub fn decode(value: &Value) -> Result<Self, String> {
        let obj = value.as_object()?;
        let name = obj
            .get("name")
            .ok_or_else(|| "missing tool name".to_string())
            .and_then(String::decode)?;
        let description = obj
            .get("description")
            .map(String::decode)
            .transpose()?
            .unwrap_or_default();
        let input_schema = obj
            .get("inputSchema")
            .ok_or_else(|| "missing tool inputSchema".to_string())
            .and_then(Object::decode)?;
        let annotations = obj
            .get("annotations")
            .map(ToolAnnotations::decode)
            .transpose()?;
        Ok(Self {
            name,
            description,
            input_schema,
            annotations,
        })
    }
}

/// Single content item returned by `tools/call`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToolContent {
    pub kind: String,
    pub text: String,
}

impl ToolContent {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            kind: "text".into(),
            text: text.into(),
        }
    }

    pub fn encode(&self) -> Value {
        let mut obj = Object::new();
        obj.insert("type".into(), Value::String(self.kind.clone()));
        obj.insert("text".into(), Value::String(self.text.clone()));
        Value::Object(obj)
    }

    pub fn decode(value: &Value) -> Result<Self, String> {
        let obj = value.as_object()?;
        let kind = obj
            .get("type")
            .ok_or_else(|| "missing content type".to_string())
            .and_then(String::decode)?;
        let text = obj
            .get("text")
            .map(String::decode)
            .transpose()?
            .unwrap_or_default();
        Ok(Self { kind, text })
    }
}

/// Result of `tools/call`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CallToolResult {
    pub content: Vec<ToolContent>,
    pub is_error: bool,
}

impl CallToolResult {
    pub fn ok_text(text: impl Into<String>) -> Self {
        Self {
            content: vec![ToolContent::text(text)],
            is_error: false,
        }
    }

    pub fn error_text(text: impl Into<String>) -> Self {
        Self {
            content: vec![ToolContent::text(text)],
            is_error: true,
        }
    }

    pub fn encode(&self) -> Value {
        let mut obj = Object::new();
        obj.insert(
            "content".into(),
            Value::Array(self.content.iter().map(ToolContent::encode).collect()),
        );
        obj.insert("isError".into(), Value::Bool(self.is_error));
        Value::Object(obj)
    }

    pub fn decode(value: &Value) -> Result<Self, String> {
        let obj = value.as_object()?;
        let content_raw = obj
            .get("content")
            .ok_or_else(|| "missing content array".to_string())?;
        let items = match content_raw {
            Value::Array(items) => items
                .iter()
                .map(ToolContent::decode)
                .collect::<Result<Vec<_>, _>>()?,
            _ => return Err("content must be an array".into()),
        };
        let is_error = obj
            .get("isError")
            .map(bool::decode)
            .transpose()?
            .unwrap_or(false);
        Ok(Self {
            content: items,
            is_error,
        })
    }
}

/// Helper to construct a JSON Schema object with string/integer properties.
pub fn object_schema(properties: &[(&str, &str, &str)], required_fields: &[&str]) -> Object {
    let mut props = Object::new();
    for (name, ty, desc) in properties {
        let mut prop = Object::new();
        prop.insert("type".into(), Value::String((*ty).into()));
        prop.insert("description".into(), Value::String((*desc).into()));
        props.insert((*name).into(), Value::Object(prop));
    }
    let mut schema = Object::new();
    schema.insert("type".into(), Value::String("object".into()));
    schema.insert("properties".into(), Value::Object(props));
    schema.insert("additionalProperties".into(), Value::Bool(false));
    if !required_fields.is_empty() {
        schema.insert(
            "required".into(),
            Value::Array(
                required_fields
                    .iter()
                    .map(|name| Value::String((*name).into()))
                    .collect(),
            ),
        );
    }
    schema
}

/// Extracts `_meta["io.modelcontextprotocol/protocolVersion"]` when present.
pub fn extract_meta_version(params: &Object) -> Result<Option<String>, RpcError> {
    let Some(meta_val) = params.get("_meta") else {
        return Ok(None);
    };
    let meta = meta_val
        .as_object()
        .map_err(|_| RpcError::invalid_params("_meta must be an object"))?;
    let Some(ver_val) = meta.get(META_PROTOCOL_VERSION) else {
        return Ok(None);
    };
    let version = String::decode(ver_val)
        .map_err(|_| RpcError::invalid_params("_meta protocolVersion must be a string"))?;
    Ok(Some(version))
}

/// Extracts `_meta["io.knobler/tainted"]` boolean flag (defaults to false).
pub fn extract_meta_tainted(params: &Object) -> Result<bool, RpcError> {
    let Some(meta_val) = params.get("_meta") else {
        return Ok(false);
    };
    let meta = meta_val
        .as_object()
        .map_err(|_| RpcError::invalid_params("_meta must be an object"))?;
    let Some(taint_val) = meta.get(META_KNOBLER_TAINTED) else {
        return Ok(false);
    };
    bool::decode(taint_val)
        .map_err(|_| RpcError::invalid_params("_meta io.knobler/tainted must be a boolean"))
}

/// Result of MCP `2026-07-28` `server/discover`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiscoverResult {
    pub supported_versions: Vec<String>,
    pub server_info: PeerInfo,
    pub tools_list_changed: bool,
    pub ttl_ms: u64,
    pub cache_scope: String,
}

impl DiscoverResult {
    pub fn encode(&self) -> Value {
        let mut tools_cap = Object::new();
        tools_cap.insert("listChanged".into(), Value::Bool(self.tools_list_changed));
        let mut caps = Object::new();
        caps.insert("tools".into(), Value::Object(tools_cap));

        let mut meta = Object::new();
        meta.insert(META_SERVER_INFO.into(), self.server_info.encode());

        let mut obj = Object::new();
        obj.insert("resultType".into(), Value::String("complete".into()));
        obj.insert(
            "supportedVersions".into(),
            Value::Array(
                self.supported_versions
                    .iter()
                    .map(|v| Value::String(v.clone()))
                    .collect(),
            ),
        );
        obj.insert("capabilities".into(), Value::Object(caps));
        obj.insert("_meta".into(), Value::Object(meta));
        obj.insert("ttlMs".into(), self.ttl_ms.encode());
        obj.insert("cacheScope".into(), Value::String(self.cache_scope.clone()));
        Value::Object(obj)
    }

    pub fn decode(value: &Value) -> Result<Self, String> {
        let obj = value.as_object()?;
        let versions_raw = obj
            .get("supportedVersions")
            .ok_or_else(|| "missing supportedVersions".to_string())?;
        let supported_versions = match versions_raw {
            Value::Array(items) => items
                .iter()
                .map(String::decode)
                .collect::<Result<Vec<_>, _>>()?,
            _ => return Err("supportedVersions must be an array".into()),
        };
        let server_info = obj
            .get("_meta")
            .and_then(|v| v.as_object().ok())
            .and_then(|meta| meta.get(META_SERVER_INFO))
            .map(PeerInfo::decode)
            .transpose()?
            .unwrap_or_else(|| PeerInfo {
                name: "unknown".into(),
                version: "0.0.0".into(),
            });
        let tools_list_changed = obj
            .get("capabilities")
            .and_then(|v| v.as_object().ok())
            .and_then(|caps| caps.get("tools"))
            .and_then(|v| v.as_object().ok())
            .and_then(|tools| tools.get("listChanged"))
            .map(bool::decode)
            .transpose()?
            .unwrap_or(false);
        let ttl_ms = obj
            .get("ttlMs")
            .map(u64::decode)
            .transpose()?
            .unwrap_or(0);
        let cache_scope = obj
            .get("cacheScope")
            .map(String::decode)
            .transpose()?
            .unwrap_or_else(|| "private".into());
        Ok(Self {
            supported_versions,
            server_info,
            tools_list_changed,
            ttl_ms,
            cache_scope,
        })
    }
}

/// Result of MCP `2025-11-25` `initialize`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InitializeResult {
    pub protocol_version: String,
    pub server_info: PeerInfo,
    pub tools_list_changed: bool,
}

impl InitializeResult {
    pub fn encode(&self) -> Value {
        let mut tools_cap = Object::new();
        tools_cap.insert("listChanged".into(), Value::Bool(self.tools_list_changed));
        let mut caps = Object::new();
        caps.insert("tools".into(), Value::Object(tools_cap));

        let mut obj = Object::new();
        obj.insert(
            "protocolVersion".into(),
            Value::String(self.protocol_version.clone()),
        );
        obj.insert("capabilities".into(), Value::Object(caps));
        obj.insert("serverInfo".into(), self.server_info.encode());
        Value::Object(obj)
    }

    pub fn decode(value: &Value) -> Result<Self, String> {
        let obj = value.as_object()?;
        let protocol_version = obj
            .get("protocolVersion")
            .ok_or_else(|| "missing protocolVersion".to_string())
            .and_then(String::decode)?;
        let server_info = obj
            .get("serverInfo")
            .ok_or_else(|| "missing serverInfo".to_string())
            .and_then(PeerInfo::decode)?;
        let tools_list_changed = obj
            .get("capabilities")
            .and_then(|v| v.as_object().ok())
            .and_then(|caps| caps.get("tools"))
            .and_then(|v| v.as_object().ok())
            .and_then(|tools| tools.get("listChanged"))
            .map(bool::decode)
            .transpose()?
            .unwrap_or(false);
        Ok(Self {
            protocol_version,
            server_info,
            tools_list_changed,
        })
    }
}
