//! KNOBLER MCP client for external tool servers.
//!
//! Connects to external MCP peers using only pinned protocol revisions:
//! - `2026-07-28` (`server/discover` + per-request `_meta`)
//! - `2025-11-25` (`initialize` + `notifications/initialized`)
//!
//! Every external tool output is returned wrapped in `TaintedToolOutput` with
//! `tainted = true` and explicit provenance, matching `docs/CONTRACTS.md`.
//! Subprocess transports terminate and reap their child on `shutdown()` or `Drop`
//! so STOP reaches every spawned process.

use std::{
    collections::BTreeSet,
    fmt,
    io::{self, BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use knobler_policy::{Boundary, Capability, PolicyDecision};
use knobler_proto::{Object, Value, Wire};
use knobler_store::Store;

use crate::{
    policy::{PolicyGate, hebrew_denial_message},
    protocol::{
        COMPAT_PROTOCOL_VERSION, CallToolResult, DiscoverResult, ERR_METHOD_NOT_FOUND,
        InitializeResult, META_CLIENT_CAPABILITIES, META_CLIENT_INFO, META_PROTOCOL_VERSION,
        PINNED_PROTOCOL_VERSION, PeerInfo, ProtocolMode, RequestId, RpcError, RpcRequest,
        RpcResponse, SUPPORTED_PROTOCOL_VERSIONS, ToolDefinition, is_supported_protocol_version,
    },
};

/// Errors returned by `McpClient`.
#[derive(Debug)]
pub enum ClientError {
    Io(io::Error),
    Protocol(String),
    Rpc(RpcError),
    UnsupportedProtocolVersion {
        negotiated: Option<String>,
        supported: Vec<String>,
    },
    PolicyDenied {
        decision: PolicyDecision,
        check_id: String,
        audit_seq: i64,
        message: String,
    },
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "MCP transport I/O error: {err}"),
            Self::Protocol(msg) => write!(f, "MCP protocol error: {msg}"),
            Self::Rpc(err) => write!(f, "{err}"),
            Self::UnsupportedProtocolVersion {
                negotiated,
                supported,
            } => write!(
                f,
                "MCP peer protocol version {:?} is not in pinned set {:?} (peer offered {:?})",
                negotiated, SUPPORTED_PROTOCOL_VERSIONS, supported
            ),
            Self::PolicyDenied {
                decision,
                check_id,
                audit_seq,
                message,
            } => write!(
                f,
                "MCP tool call blocked by policy ({decision:?}, check={check_id}, seq={audit_seq}): {message}"
            ),
        }
    }
}

impl std::error::Error for ClientError {}

impl From<io::Error> for ClientError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

/// External MCP tool output, always tagged as tainted with provenance.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaintedToolOutput {
    pub result: CallToolResult,
    pub tainted: bool,
    pub provenance: String,
}

/// Connector health snapshot aligned with the automation role contract.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConnectorStatus {
    pub name: String,
    pub configured: bool,
    pub authenticated: bool,
    pub protocol_version: Option<String>,
    pub last_probe_at: Option<u64>,
    pub tested_ops: Vec<String>,
    pub current_failure: Option<String>,
}

impl ConnectorStatus {
    pub fn new(name: impl Into<String>, configured: bool) -> Self {
        Self {
            name: name.into(),
            configured,
            authenticated: false,
            protocol_version: None,
            last_probe_at: None,
            tested_ops: Vec::new(),
            current_failure: None,
        }
    }

    pub fn encode(&self) -> Value {
        let mut obj = Object::new();
        obj.insert("name".into(), Value::String(self.name.clone()));
        obj.insert("configured".into(), Value::Bool(self.configured));
        obj.insert("authenticated".into(), Value::Bool(self.authenticated));
        obj.insert(
            "protocol_version".into(),
            self.protocol_version
                .as_ref()
                .map_or(Value::Null, |v| Value::String(v.clone())),
        );
        obj.insert(
            "last_probe_at".into(),
            self.last_probe_at
                .map_or(Value::Null, |ts| ts.encode()),
        );
        obj.insert(
            "tested_ops".into(),
            Value::Array(
                self.tested_ops
                    .iter()
                    .map(|op| Value::String(op.clone()))
                    .collect(),
            ),
        );
        obj.insert(
            "current_failure".into(),
            self.current_failure
                .as_ref()
                .map_or(Value::Null, |f| Value::String(f.clone())),
        );
        Value::Object(obj)
    }
}

/// Line-oriented JSON-RPC transport abstraction.
pub trait Transport {
    fn send_line(&mut self, line: &str) -> io::Result<()>;
    fn recv_line(&mut self) -> io::Result<Option<String>>;
    fn shutdown(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Generic in-process transport over any `BufRead` + `Write` pair.
pub struct StreamTransport<R: BufRead, W: Write> {
    reader: R,
    writer: W,
    pending: Vec<u8>,
}

impl<R: BufRead, W: Write> StreamTransport<R, W> {
    pub fn new(reader: R, writer: W) -> Self {
        Self {
            reader,
            writer,
            pending: Vec::new(),
        }
    }
}

impl<R: BufRead, W: Write> Transport for StreamTransport<R, W> {
    fn send_line(&mut self, line: &str) -> io::Result<()> {
        self.writer.write_all(line.as_bytes())?;
        if !line.ends_with('\n') {
            self.writer.write_all(b"\n")?;
        }
        self.writer.flush()
    }

    fn recv_line(&mut self) -> io::Result<Option<String>> {
        knoblerd::read_line(&mut self.reader, &mut self.pending)
    }
}

/// Stdio subprocess transport that guarantees child termination on shutdown or drop.
pub struct StdioTransport {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    pending: Vec<u8>,
}

impl StdioTransport {
    pub fn spawn(program: &str, args: &[&str]) -> io::Result<Self> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("child stdin unavailable"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("child stdout unavailable"))?;
        Ok(Self {
            child,
            stdin: Some(stdin),
            stdout: BufReader::new(stdout),
            pending: Vec::new(),
        })
    }

    pub fn child_id(&self) -> u32 {
        self.child.id()
    }
}

impl Transport for StdioTransport {
    fn send_line(&mut self, line: &str) -> io::Result<()> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::BrokenPipe, "transport shut down"))?;
        stdin.write_all(line.as_bytes())?;
        if !line.ends_with('\n') {
            stdin.write_all(b"\n")?;
        }
        stdin.flush()
    }

    fn recv_line(&mut self) -> io::Result<Option<String>> {
        knoblerd::read_line(&mut self.stdout, &mut self.pending)
    }

    fn shutdown(&mut self) -> io::Result<()> {
        self.stdin.take();
        if self.child.try_wait()?.is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        Ok(())
    }
}

impl Drop for StdioTransport {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

/// Pinned MCP client for external tool servers.
pub struct McpClient<T: Transport> {
    transport: T,
    server_name: String,
    client_info: PeerInfo,
    next_id: i64,
    mode: Option<ProtocolMode>,
    server_info: Option<PeerInfo>,
    status: ConnectorStatus,
}

impl<T: Transport> McpClient<T> {
    pub fn new(transport: T, server_name: impl Into<String>, client_info: PeerInfo) -> Self {
        let server_name = server_name.into();
        let status = ConnectorStatus::new(server_name.clone(), true);
        Self {
            transport,
            server_name,
            client_info,
            next_id: 1,
            mode: None,
            server_info: None,
            status,
        }
    }

    pub fn mode(&self) -> Option<ProtocolMode> {
        self.mode
    }

    pub fn server_info(&self) -> Option<&PeerInfo> {
        self.server_info.as_ref()
    }

    pub fn status(&self) -> &ConnectorStatus {
        &self.status
    }

    pub fn shutdown(&mut self) -> io::Result<()> {
        self.transport.shutdown()
    }

    pub fn into_transport(self) -> T {
        self.transport
    }

    /// Connects using MCP `2026-07-28` (`server/discover`). Rejects peers that do not support `2026-07-28`.
    pub fn connect_stateless(&mut self) -> Result<DiscoverResult, ClientError> {
        let mut params = Object::new();
        params.insert("_meta".into(), self.stateless_meta(true));
        let value = self.send_request("server/discover", params)?;
        let result = DiscoverResult::decode(&value).map_err(ClientError::Protocol)?;
        if !result
            .supported_versions
            .iter()
            .any(|v| v == PINNED_PROTOCOL_VERSION)
        {
            let err = ClientError::UnsupportedProtocolVersion {
                negotiated: None,
                supported: result.supported_versions.clone(),
            };
            self.status.current_failure = Some(err.to_string());
            return Err(err);
        }
        self.mode = Some(ProtocolMode::Stateless2026);
        self.server_info = Some(result.server_info.clone());
        self.status.authenticated = true;
        self.status.protocol_version = Some(PINNED_PROTOCOL_VERSION.into());
        self.status.current_failure = None;
        Ok(result)
    }

    /// Connects using MCP `2025-11-25` (`initialize` + `notifications/initialized`).
    /// Rejects peers that negotiate any unpinned protocol version.
    pub fn connect_stateful(&mut self) -> Result<InitializeResult, ClientError> {
        let mut params = Object::new();
        params.insert(
            "protocolVersion".into(),
            Value::String(COMPAT_PROTOCOL_VERSION.into()),
        );
        params.insert("capabilities".into(), Value::Object(Object::new()));
        params.insert("clientInfo".into(), self.client_info.encode());
        let value = self.send_request("initialize", params)?;
        let result = InitializeResult::decode(&value).map_err(ClientError::Protocol)?;
        if !is_supported_protocol_version(&result.protocol_version) {
            let err = ClientError::UnsupportedProtocolVersion {
                negotiated: Some(result.protocol_version.clone()),
                supported: vec![result.protocol_version.clone()],
            };
            self.status.current_failure = Some(err.to_string());
            return Err(err);
        }
        let negotiated_mode = ProtocolMode::from_version(&result.protocol_version)
            .ok_or_else(|| ClientError::Protocol("invalid negotiated version".into()))?;
        self.send_notification("notifications/initialized", Object::new())?;
        self.mode = Some(negotiated_mode);
        self.server_info = Some(result.server_info.clone());
        self.status.authenticated = true;
        self.status.protocol_version = Some(result.protocol_version.clone());
        self.status.current_failure = None;
        Ok(result)
    }

    /// Tries pinned `2026-07-28` (`server/discover`) first and falls back strictly to
    /// pinned `2025-11-25` (`initialize`). Never accepts an unpinned revision.
    pub fn connect_auto(&mut self) -> Result<ProtocolMode, ClientError> {
        match self.connect_stateless() {
            Ok(_) => Ok(ProtocolMode::Stateless2026),
            Err(ClientError::Rpc(err)) if err.code == ERR_METHOD_NOT_FOUND => {
                self.connect_stateful()?;
                Ok(self.mode.unwrap_or(ProtocolMode::Stateful2025))
            }
            Err(ClientError::UnsupportedProtocolVersion { supported, .. })
                if supported.iter().any(|v| v == COMPAT_PROTOCOL_VERSION) =>
            {
                self.connect_stateful()?;
                Ok(self.mode.unwrap_or(ProtocolMode::Stateful2025))
            }
            Err(err) => Err(err),
        }
    }

    pub fn ping(&mut self) -> Result<(), ClientError> {
        let mut params = Object::new();
        self.attach_mode_meta(&mut params);
        let _ = self.send_request("ping", params)?;
        Ok(())
    }

    pub fn list_tools(&mut self) -> Result<Vec<ToolDefinition>, ClientError> {
        if self.mode.is_none() {
            return Err(ClientError::Protocol(
                "client is not connected; call connect_stateless, connect_stateful, or connect_auto first".into(),
            ));
        }
        let mut params = Object::new();
        self.attach_mode_meta(&mut params);
        let value = self.send_request("tools/list", params)?;
        let obj = value.as_object().map_err(ClientError::Protocol)?;
        let raw_tools = obj
            .get("tools")
            .ok_or_else(|| ClientError::Protocol("tools/list response missing 'tools'".into()))?;
        match raw_tools {
            Value::Array(items) => items
                .iter()
                .map(ToolDefinition::decode)
                .collect::<Result<Vec<_>, _>>()
                .map_err(ClientError::Protocol),
            _ => Err(ClientError::Protocol("tools field must be an array".into())),
        }
    }

    /// Calls a tool on the external peer and wraps the response as tainted with provenance.
    pub fn call_tool(
        &mut self,
        name: &str,
        arguments: Object,
    ) -> Result<TaintedToolOutput, ClientError> {
        if self.mode.is_none() {
            return Err(ClientError::Protocol(
                "client is not connected; connect before calling tools".into(),
            ));
        }
        let mut params = Object::new();
        params.insert("name".into(), Value::String(name.into()));
        params.insert("arguments".into(), Value::Object(arguments));
        self.attach_mode_meta(&mut params);
        let value = self.send_request("tools/call", params)?;
        let result = CallToolResult::decode(&value).map_err(ClientError::Protocol)?;
        Ok(TaintedToolOutput {
            result,
            tainted: true,
            provenance: format!("mcp://{}/{}", self.server_name, name),
        })
    }

    /// Authorizes an outbound external MCP tool call against `knobler_policy` and logs the
    /// decision in `knobler_store` before transmitting `tools/call`.
    #[allow(clippy::too_many_arguments)]
    pub fn call_tool_under_policy(
        &mut self,
        store: &mut Store,
        policy: &mut PolicyGate,
        name: &str,
        arguments: Object,
        extra_sinks: &BTreeSet<Capability>,
        cost: u64,
        input_tainted: bool,
    ) -> Result<TaintedToolOutput, ClientError> {
        let mut effects = extra_sinks.clone();
        effects.insert(Capability::Tool(format!(
            "mcp.client.{}.{}",
            self.server_name, name
        )));
        let outcome = policy
            .authorize_call(store, None, Boundary::Dispatch, &effects, cost, input_tainted)
            .map_err(ClientError::Protocol)?;
        if outcome.decision != PolicyDecision::Allow {
            return Err(ClientError::PolicyDenied {
                decision: outcome.decision,
                check_id: outcome.check_id,
                audit_seq: outcome.audit_seq,
                message: hebrew_denial_message(name, outcome.decision),
            });
        }
        self.call_tool(name, arguments)
    }

    /// Runs a live connectivity probe (`ping` and `tools/list`) and updates `ConnectorStatus`.
    pub fn probe(&mut self, now: u64) -> ConnectorStatus {
        self.status.last_probe_at = Some(now);
        self.status.tested_ops.clear();
        if self.mode.is_none() {
            if let Err(err) = self.connect_auto() {
                self.status.authenticated = false;
                self.status.current_failure = Some(err.to_string());
                return self.status.clone();
            }
            self.status.tested_ops.push("handshake".into());
        }
        if let Err(err) = self.ping() {
            self.status.current_failure = Some(err.to_string());
            return self.status.clone();
        }
        self.status.tested_ops.push("ping".into());
        match self.list_tools() {
            Ok(_) => {
                self.status.tested_ops.push("tools/list".into());
                self.status.authenticated = true;
                self.status.current_failure = None;
            }
            Err(err) => {
                self.status.current_failure = Some(err.to_string());
            }
        }
        self.status.clone()
    }

    fn stateless_meta(&self, include_client_info: bool) -> Value {
        let mut meta = Object::new();
        meta.insert(
            META_PROTOCOL_VERSION.into(),
            Value::String(PINNED_PROTOCOL_VERSION.into()),
        );
        if include_client_info {
            meta.insert(META_CLIENT_INFO.into(), self.client_info.encode());
            meta.insert(
                META_CLIENT_CAPABILITIES.into(),
                Value::Object(Object::new()),
            );
        }
        Value::Object(meta)
    }

    fn attach_mode_meta(&self, params: &mut Object) {
        if self.mode == Some(ProtocolMode::Stateless2026) {
            params.insert("_meta".into(), self.stateless_meta(false));
        }
    }

    fn send_notification(&mut self, method: &str, params: Object) -> Result<(), ClientError> {
        let req = RpcRequest {
            id: None,
            method: method.into(),
            params,
        };
        let line = req.encode().to_json();
        self.transport.send_line(&line)?;
        Ok(())
    }

    fn send_request(&mut self, method: &str, params: Object) -> Result<Value, ClientError> {
        let id = RequestId::Number(self.next_id);
        self.next_id += 1;
        let req = RpcRequest {
            id: Some(id.clone()),
            method: method.into(),
            params,
        };
        let line = req.encode().to_json();
        self.transport.send_line(&line)?;

        loop {
            let Some(raw_line) = self.transport.recv_line()? else {
                return Err(ClientError::Io(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "MCP peer closed stream before responding",
                )));
            };
            let trimmed = raw_line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let value = Value::parse(trimmed).map_err(ClientError::Protocol)?;
            // Ignore server-initiated notifications while waiting for the matching response.
            if let Ok(obj) = value.as_object() {
                if obj.contains_key("method") && !obj.contains_key("id") {
                    continue;
                }
            }
            let response = RpcResponse::decode(&value).map_err(ClientError::Protocol)?;
            if response.id.as_ref() != Some(&id) {
                return Err(ClientError::Protocol(format!(
                    "mismatched JSON-RPC response id: expected {id:?}, got {:?}",
                    response.id
                )));
            }
            if let Some(error) = response.error {
                return Err(ClientError::Rpc(error));
            }
            return response
                .result
                .ok_or_else(|| ClientError::Protocol("response missing result".into()));
        }
    }
}
